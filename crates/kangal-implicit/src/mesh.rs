// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Nets preview mesh (docs/design/implicit-core.md §5).
//!
//! The field is clipped to the requested box (so the mesh is closed even
//! where the shape leaves it) and sampled on a grid one cell larger on every
//! side. The octree search hands out the cells near the surface with their
//! shortened tapes; every cell with a sign change among its corners gets
//! one vertex: the mean of the crossings on its edges, pulled onto the
//! surface by Newton steps along the gradient and kept in the cell. Every
//! grid edge with a sign change gives a quad joining the four cells around
//! it, turned so it faces from inside (`f < 0`) to outside, and split along
//! its shorter diagonal. The result is closed and consistently oriented.
//!
//! Values that are not finite (a leaf giving NaN or infinity) never reach
//! a vertex: NaN counts as outside, a crossing next to an infinite or NaN
//! corner sits at the finite corner (or the middle of the edge), a Newton
//! step with a value or gradient that is not finite is skipped, and such a
//! normal is zero. [`MeshStats::non_finite`] counts what was met.

use crate::error::MeshError;
use crate::eval::{GradEval, PointEval};
use crate::search::{visit_surface_cells, Grid, Limits, SearchStats};
use crate::tape::Tape;
use glam::DVec3;
use std::collections::HashMap;

/// What to mesh and how finely.
#[derive(Clone, Debug)]
pub struct MeshSpec {
    /// The box to mesh; the shape is cut off at its sides.
    pub lo: DVec3,
    pub hi: DVec3,
    /// Grid cell size.
    pub cell: f64,
    pub limits: Limits,
    /// Newton steps pulling each vertex onto the surface (0 keeps the mean
    /// of the edge crossings).
    pub newton_steps: usize,
}

impl MeshSpec {
    pub fn new(lo: DVec3, hi: DVec3, cell: f64) -> MeshSpec {
        MeshSpec {
            lo,
            hi,
            cell,
            limits: Limits::default(),
            newton_steps: 2,
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> MeshSpec {
        self.limits = limits;
        self
    }
}

/// An indexed triangle mesh with a normal per vertex.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<DVec3>,
    pub normals: Vec<DVec3>,
    /// Counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

/// Counts of a finished mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MeshStats {
    pub search: SearchStats,
    /// Grid corners evaluated.
    pub corners: usize,
    pub vertices: usize,
    pub triangles: usize,
    /// Corner values, Newton steps and normals that were not finite and
    /// were worked around (see the module notes).
    pub non_finite: usize,
}

impl Mesh {
    /// Whether every edge is used as often in one direction as in the other
    /// (closed and consistently oriented) and no triangle repeats a vertex.
    pub fn is_closed(&self) -> bool {
        let mut count: HashMap<(u32, u32), i64> = HashMap::new();
        for t in &self.triangles {
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                return false;
            }
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a < b {
                    *count.entry((a, b)).or_default() += 1;
                } else {
                    *count.entry((b, a)).or_default() -= 1;
                }
            }
        }
        count.values().all(|&c| c == 0)
    }

    /// Enclosed volume (divergence theorem); positive for an outward mesh.
    pub fn volume(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.positions[i as usize]);
                a.dot(b.cross(c))
            })
            .sum::<f64>()
            / 6.0
    }

    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.positions[i as usize]);
                (b - a).cross(c - a).length() * 0.5
            })
            .sum()
    }

    /// Binary STL (little-endian, `f32`, facet normals from the triangles).
    pub fn to_stl(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(84 + 50 * self.triangles.len());
        let mut header = [0u8; 80];
        let title = b"Implicit preview mesh";
        header[..title.len()].copy_from_slice(title);
        out.extend_from_slice(&header);
        out.extend_from_slice(&(self.triangles.len() as u32).to_le_bytes());
        let put = |out: &mut Vec<u8>, v: DVec3| {
            for x in [v.x, v.y, v.z] {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        };
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| self.positions[i as usize]);
            put(&mut out, (b - a).cross(c - a).normalize_or_zero());
            put(&mut out, a);
            put(&mut out, b);
            put(&mut out, c);
            out.extend_from_slice(&[0, 0]);
        }
        out
    }
}

/// Packs a grid index (each part below 2^21) into one key.
fn pack(i: [u32; 3]) -> u64 {
    i[0] as u64 | (i[1] as u64) << 21 | (i[2] as u64) << 42
}

fn plus(i: [u32; 3], o: [u32; 3]) -> [u32; 3] {
    [i[0] + o[0], i[1] + o[1], i[2] + o[2]]
}

/// Corner offsets of a cell; corner `c` has bit k set for +1 along axis k.
fn offset(c: usize) -> [u32; 3] {
    [(c & 1) as u32, ((c >> 1) & 1) as u32, ((c >> 2) & 1) as u32]
}

/// The twelve edges of a cell as (start corner, axis).
fn cell_edges() -> [(usize, usize); 12] {
    let mut out = [(0, 0); 12];
    let mut n = 0;
    for a in 0..3 {
        for c in 0..8 {
            if (c >> a) & 1 == 0 {
                out[n] = (c, a);
                n += 1;
            }
        }
    }
    out
}

/// Where on an edge from value `f0` to `f1` (of different signs) the zero
/// lies, as a fraction in `[0, 1]`, for any values: an infinite or NaN end
/// puts it at the other end, two of them at the middle.
fn crossing(f0: f64, f1: f64) -> f64 {
    match (f0.is_finite(), f1.is_finite()) {
        (true, true) => {
            let s = f0 / (f0 - f1);
            if s.is_finite() {
                s.clamp(0.0, 1.0)
            } else {
                0.5
            }
        }
        (true, false) => 0.0,
        (false, true) => 1.0,
        (false, false) => 0.5,
    }
}

/// Meshes the zero set of `tape` inside the spec's box.
pub fn mesh(tape: &Tape, spec: &MeshSpec) -> Result<(Mesh, MeshStats), MeshError> {
    let grid = Grid::around(spec.lo, spec.hi, spec.cell)?;
    let clipped = tape.clipped(spec.lo, spec.hi);
    let edges = cell_edges();
    let mut corners: HashMap<u64, f64> = HashMap::new();
    let mut vertex_of: HashMap<u64, u32> = HashMap::new();
    let mut cells: Vec<[u32; 3]> = Vec::new();
    let mut mesh = Mesh::default();
    let mut pe = PointEval::new();
    let mut ge = GradEval::new();
    let mut stats = MeshStats::default();
    let h = grid.cell;

    let search = visit_surface_cells(&clipped, &grid, &spec.limits, &mut |cell, t| {
        let mut f = [0.0f64; 8];
        for (c, v) in f.iter_mut().enumerate() {
            let i = plus(cell, offset(c));
            *v = *corners.entry(pack(i)).or_insert_with(|| {
                stats.corners += 1;
                let v = pe.eval(t, grid.corner(i));
                if !v.is_finite() {
                    stats.non_finite += 1;
                }
                v
            });
        }
        let inside = f.iter().filter(|&&v| v < 0.0).count();
        if inside == 0 || inside == 8 {
            return Ok(());
        }
        let lo = grid.corner(cell);
        let mut sum = DVec3::ZERO;
        let mut n = 0.0;
        for &(c, a) in &edges {
            let d = c | (1 << a);
            if (f[c] < 0.0) != (f[d] < 0.0) {
                let s = crossing(f[c], f[d]);
                let p0 = grid.corner(plus(cell, offset(c)));
                let mut p = p0;
                p[a] += s * h;
                sum += p;
                n += 1.0;
            }
        }
        let mut p = sum / n;
        let hi = lo + DVec3::splat(h);
        for _ in 0..spec.newton_steps {
            let (v, g) = ge.eval(t, p);
            let g2 = g.length_squared();
            if !(v.is_finite() && g2.is_finite()) {
                stats.non_finite += 1;
                break;
            }
            if g2 > 1e-24 {
                let next = (p - g * (v / g2)).clamp(lo, hi);
                if next.is_finite() {
                    p = next;
                }
            }
        }
        let g = ge.eval(t, p).1;
        if !g.is_finite() {
            stats.non_finite += 1;
        }
        let normal = if g.is_finite() {
            g.normalize_or_zero()
        } else {
            DVec3::ZERO
        };
        vertex_of.insert(pack(cell), mesh.positions.len() as u32);
        mesh.positions.push(p);
        mesh.normals.push(normal);
        cells.push(cell);
        Ok(())
    })?;
    stats.search = search;

    for &cell in &cells {
        for &(c, a) in &edges {
            let d = c | (1 << a);
            let s = plus(cell, offset(c));
            let (f0, f1) = (corners[&pack(s)], corners[&pack(plus(cell, offset(d)))]);
            if (f0 < 0.0) == (f1 < 0.0) {
                continue;
            }
            let (b, e) = ((a + 1) % 3, (a + 2) % 3);
            if s[b] == 0 || s[e] == 0 {
                return Err(MeshError::Inconsistent);
            }
            let mut sb = s;
            sb[b] -= 1;
            let mut se = s;
            se[e] -= 1;
            let mut sbe = sb;
            sbe[e] -= 1;
            let mut quad = [0u32; 4];
            for (q, k) in quad.iter_mut().zip([s, sb, sbe, se]) {
                *q = *vertex_of.get(&pack(k)).ok_or(MeshError::Inconsistent)?;
            }
            // Only the cell whose lowest corner starts the edge emits it.
            if c != 0 {
                continue;
            }
            if f0 >= 0.0 {
                quad.reverse();
            }
            let p = quad.map(|i| mesh.positions[i as usize]);
            if p[0].distance_squared(p[2]) <= p[1].distance_squared(p[3]) {
                mesh.triangles.push([quad[0], quad[1], quad[2]]);
                mesh.triangles.push([quad[0], quad[2], quad[3]]);
            } else {
                mesh.triangles.push([quad[0], quad[1], quad[3]]);
                mesh.triangles.push([quad[1], quad[2], quad[3]]);
            }
        }
    }
    stats.vertices = mesh.positions.len();
    stats.triangles = mesh.triangles.len();
    Ok((mesh, stats))
}
