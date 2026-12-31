// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshing an implicit expression (docs/design/implicit-core.md §11).
//!
//! One dual mesher with two ways of placing a cell's vertex:
//!
//! - [`Placement::Mean`] (Surface Nets, the preview): the mean of the edge
//!   crossings, pulled onto the surface by Newton steps along the gradient.
//!   Fast and smooth; sharp edges come out rounded by about a cell.
//! - [`Placement::Qef`] (dual contouring, export): every crossing is found
//!   to a fraction of the cell by bracketed root finding, its normal is the
//!   gradient there, and the vertex minimises the distance to those tangent
//!   planes ([`crate::qef`]). Sharp edges and corners are recovered. A
//!   minimiser that leaves its cell is replaced by the minimiser kept in
//!   the cell, so a crease through the cell keeps its vertex on it.
//!
//! Creases (the edges of booleans) get three more things, so they come out
//! straight at the cell size: a feature the crossings missed is found from
//! the vertex's own projection; a vertex moves into a neighbouring cell
//! that a crease passes between its corners (no crossings, no vertex of
//! its own), unless that folds a triangle; and a bent quad is split along
//! the diagonal that lies on the surface.
//!
//! The octree search of `kangal-implicit` gives the cells near the surface
//! with their shortened tapes; the field is clipped to the requested box,
//! so the mesh is closed even where the shape leaves the box.
//!
//! A cell has one vertex per surface patch, not one in all: the crossings
//! on each face are joined as the surface crosses it (an ambiguous face by
//! its bilinear saddle, read the same from both cells), and each cycle of
//! joined crossings is a patch (manifold dual contouring, Schaefer, Ju and
//! Warren 2007). Every grid edge with a sign change makes a quad between
//! the vertices of its patch in the four cells around it, turned from
//! inside (`f < 0`) to outside. The result is a watertight 2-manifold
//! whose vertices are all distinct points where sheets pass close: a thin
//! gap or two walls in one cell share no vertex.
//! [`crate::make_manifold`] stays as a guard for what is left (a patch
//! that meets a neighbour's patch across two faces).

use crate::body::MeshBody;
use crate::fold::{fix_folds, FoldFix};
use crate::keys::{key_map, KeyMap};
use crate::qef::Qef;
use glam::DVec3;
use kangal_implicit::par;
use kangal_implicit::search::surface_cells_par;
use kangal_implicit::{GradEval, Grid, Limits, MeshError, PointEval, Tape};
use std::collections::HashMap;

/// How a cell's vertex is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Surface Nets: the mean of the crossings and `newton` Newton steps.
    Mean { newton: usize },
    /// Dual contouring: the tangent planes' minimiser (sharp features).
    Qef,
}

/// What to mesh and how.
#[derive(Clone, Debug)]
pub struct ContourSpec {
    /// The box to mesh; the shape is cut off at its sides.
    pub lo: DVec3,
    pub hi: DVec3,
    /// Grid cell size.
    pub cell: f64,
    pub placement: Placement,
    pub limits: Limits,
    /// Take out triangles folded back onto their neighbours
    /// ([`crate::fold::fix_folds`]); on at export quality (a preview is
    /// for the screen, where a fold of no width does not show and the
    /// fixing would cost a second on a coarse mesh of many folds).
    pub fix_folds: bool,
}

impl ContourSpec {
    /// The preview: Surface Nets with two Newton steps.
    pub fn preview(lo: DVec3, hi: DVec3, cell: f64) -> ContourSpec {
        ContourSpec {
            lo,
            hi,
            cell,
            placement: Placement::Mean { newton: 2 },
            limits: Limits::default(),
            fix_folds: false,
        }
    }

    /// Export quality: dual contouring with sharp features.
    pub fn export(lo: DVec3, hi: DVec3, cell: f64) -> ContourSpec {
        ContourSpec {
            placement: Placement::Qef,
            fix_folds: true,
            ..ContourSpec::preview(lo, hi, cell)
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> ContourSpec {
        self.limits = limits;
        self
    }
}

/// Counts of a finished mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContourStats {
    /// Surface cells the search handed out.
    pub cells: usize,
    /// Octree nodes evaluated.
    pub nodes: usize,
    pub vertices: usize,
    pub triangles: usize,
    /// Cells whose tangent-plane minimiser left the cell (mean used).
    pub qef_fallbacks: usize,
    /// Values, steps and normals that were not finite and were worked
    /// around (NaN counts as outside).
    pub non_finite: usize,
    /// The largest `|f| / |∇f|` at a vertex: the first-order distance of
    /// the vertices from the surface (an estimate for a field).
    pub max_vertex_error: f64,
    /// Triangles folded back onto their neighbours as placed, and what
    /// [`crate::fold::fix_folds`] did about them.
    pub folds: FoldFix,
}

fn pack(i: [u32; 3]) -> u64 {
    i[0] as u64 | (i[1] as u64) << 21 | (i[2] as u64) << 42
}

fn plus(i: [u32; 3], o: [u32; 3]) -> [u32; 3] {
    [i[0] + o[0], i[1] + o[1], i[2] + o[2]]
}

fn offset(c: usize) -> [u32; 3] {
    [(c & 1) as u32, ((c >> 1) & 1) as u32, ((c >> 2) & 1) as u32]
}

/// The twelve edges of a cell as (start corner, axis).
pub(crate) fn cell_edges() -> [(usize, usize); 12] {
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

/// The edge index of every (corner, axis) of a cell, `NONE` where the
/// corner has no edge along that axis.
pub(crate) fn edge_index(edges: &[(usize, usize); 12]) -> [[u8; 3]; 8] {
    let mut index = [[NONE; 3]; 8];
    for (e, &(c, a)) in edges.iter().enumerate() {
        index[c][a] = e as u8;
    }
    index
}

/// How far from the surface, in cells, a tangent-plane minimiser may lie
/// (by `|f| / |∇f|`) before it is pulled onto the surface.
const QEF_OFF_SURFACE: f64 = 0.05;

/// How far from the surface, in cells, a candidate that keeps features may
/// lie and still be pulled onto it.
const QEF_PULL: f64 = 0.25;

/// How many times a vertex off the surface adds the plane of its
/// projection and is placed again.
const REFINE: usize = 2;

/// How far from the surface, in cells, a vertex must lie to be refined.
const REFINE_FROM: f64 = 1e-3;

/// The cosine below which the normal at a vertex is new to its crossings
/// (20°).
const REFINE_COS: f64 = 0.94;

/// No edge, no patch.
pub(crate) const NONE: u8 = u8::MAX;

/// The six faces of a cell: their corners `[c00, c10, c01, c11]` in the
/// face's own axes `u < v`, and their edges `[u at v = 0, u at v = 1,
/// v at u = 0, v at u = 1]`.
pub(crate) fn cell_faces(index: &[[u8; 3]; 8]) -> [([usize; 4], [usize; 4]); 6] {
    let mut out = [([0; 4], [0; 4]); 6];
    let mut n = 0;
    for k in 0..3 {
        let (u, v) = match k {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        for side in 0..2 {
            let c = |bu: usize, bv: usize| side << k | bu << u | bv << v;
            let corners = [c(0, 0), c(1, 0), c(0, 1), c(1, 1)];
            let edges = [
                index[c(0, 0)][u],
                index[c(0, 1)][u],
                index[c(0, 0)][v],
                index[c(1, 0)][v],
            ]
            .map(usize::from);
            out[n] = (corners, edges);
            n += 1;
        }
    }
    out
}

/// The surface patches of a cell with corner values `f`: for every edge
/// with a sign change, the patch it belongs to (`NONE` for the others), and
/// the number of patches.
///
/// On each face the crossings are joined in pairs, the way the surface
/// crosses the face. A face with four crossings (corners alternating in
/// sign) is decided by its bilinear saddle (the asymptotic decider): the
/// diagonal whose sign the saddle has is joined across the face. The
/// decision reads only the face's four values, in the face's own order,
/// so the two cells sharing a face always agree. Every crossing then lies
/// on two pairs, so the patches are cycles of crossings: one disc each,
/// with a vertex of its own. A cell that two sheets pass through gets two
/// vertices, and the mesh is a 2-manifold without any repair.
pub(crate) fn patches(f: &[f64; 8], faces: &[([usize; 4], [usize; 4]); 6]) -> ([u8; 12], usize) {
    let edges = cell_edges();
    let crosses = |e: usize| {
        let (c, a) = edges[e];
        inside(f[c]) != inside(f[c | (1 << a)])
    };
    let mut parent: [u8; 12] = std::array::from_fn(|i| i as u8);
    fn find(parent: &mut [u8; 12], mut x: u8) -> u8 {
        while parent[x as usize] != x {
            parent[x as usize] = parent[parent[x as usize] as usize];
            x = parent[x as usize];
        }
        x
    }
    let join = |parent: &mut [u8; 12], a: usize, b: usize| {
        let (ra, rb) = (find(parent, a as u8), find(parent, b as u8));
        if ra != rb {
            parent[ra.max(rb) as usize] = ra.min(rb);
        }
    };
    for (corners, face_edges) in faces {
        let on: Vec<usize> = face_edges.iter().copied().filter(|&e| crosses(e)).collect();
        match on.len() {
            2 => join(&mut parent, on[0], on[1]),
            4 => {
                let [a00, a10, a01, a11] = corners.map(|c| f[c]);
                let saddle = (a00 * a11 - a10 * a01) / (a00 + a11 - a10 - a01);
                // NaN (a value that is not finite) counts as outside, like
                // the corners: the inside corners are then cut off.
                let [u0, u1, v0, v1] = *face_edges;
                if inside(saddle) == inside(a00) {
                    // c00 and c11 joined: c10 and c01 are cut off.
                    join(&mut parent, u0, v1);
                    join(&mut parent, u1, v0);
                } else {
                    join(&mut parent, u0, v0);
                    join(&mut parent, u1, v1);
                }
            }
            _ => {}
        }
    }
    let mut label = [NONE; 12];
    let mut of_root = [NONE; 12];
    let mut n = 0usize;
    for e in 0..12 {
        if !crosses(e) {
            continue;
        }
        let r = find(&mut parent, e as u8) as usize;
        if of_root[r] == NONE {
            of_root[r] = n as u8;
            n += 1;
        }
        label[e] = of_root[r];
    }
    (label, n)
}

/// Where between `f0` and `f1` (of different signs) the zero lies by
/// linear interpolation, for any values: an end that is not finite puts it
/// at the other end, two such ends at the middle.
pub(crate) fn crossing(f0: f64, f1: f64) -> f64 {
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

/// Is the value inside? NaN is outside.
pub(crate) fn inside(v: f64) -> bool {
    v < 0.0
}

/// The zero of `f` on the segment `p0 → p0 + d` where the ends have values
/// `f0` and `f1` of different signs: regula falsi (Illinois) kept in the
/// bracket, a few steps.
fn root(pe: &mut PointEval, t: &Tape, p0: DVec3, d: DVec3, f0: f64, f1: f64) -> f64 {
    let (mut a, mut b) = (0.0f64, 1.0f64);
    let (mut fa, mut fb) = (f0, f1);
    if !(fa.is_finite() && fb.is_finite()) {
        return crossing(f0, f1);
    }
    let mut side = 0i8;
    for _ in 0..6 {
        let s = (a * fb - b * fa) / (fb - fa);
        if !s.is_finite() || s <= a || s >= b {
            break;
        }
        let fs = pe.eval(t, p0 + d * s);
        if !fs.is_finite() {
            break;
        }
        if inside(fs) == inside(fa) {
            a = s;
            fa = fs;
            if side == -1 {
                fb *= 0.5;
            }
            side = -1;
        } else {
            b = s;
            fb = fs;
            if side == 1 {
                fa *= 0.5;
            }
            side = 1;
        }
        if (b - a) < 1e-6 {
            break;
        }
    }
    if fa.abs() <= fb.abs() {
        a
    } else {
        b
    }
}

/// The value and gradient at `p`, with a gradient that does not vanish
/// where the field is not smooth.
///
/// Exact distances are built from `max(q, 0)`, `min(m, 0)` and lengths: on
/// a box's side (and at every grid corner on it when the side lies on a
/// grid plane) these meet at zero, and the gradient taken there is zero.
/// Then the gradients a hair (`1e-6` of a cell) off `p` along the three
/// axes, both ways, are averaged over those that have a direction: on a
/// side that is the side's normal.
fn gradient(ge: &mut GradEval, t: &Tape, p: DVec3, h: f64) -> (f64, DVec3) {
    let (v, g) = ge.eval(t, p);
    if g.is_finite() && g.length_squared() > 1e-24 {
        return (v, g);
    }
    let eps = 1e-6 * h;
    let mut sum = DVec3::ZERO;
    let mut n = 0.0;
    for k in 0..3 {
        for sign in [1.0, -1.0] {
            let mut d = DVec3::ZERO;
            d[k] = sign * eps;
            let g = ge.eval(t, p + d).1;
            if g.is_finite() && g.length_squared() > 1e-24 {
                sum += g;
                n += 1.0;
            }
        }
    }
    (v, if n > 0.0 { sum / n } else { g })
}

/// The unit normal of the surface at the crossing `p`, found on an edge
/// whose inside end lies along `inward` (the edge vector).
///
/// The gradient at `p` itself is used when it has a direction. A surface
/// through a grid corner or along a grid plane (a box whose sides are a
/// whole number of cells from the grid) puts `p` where the exact distances
/// are not smooth: `max(q, 0)` and `min(m, 0)` meet at zero and the
/// gradient taken there may vanish. Then the gradient is taken a hair off
/// the surface, inside first (where an exact distance's gradient is the
/// normal of the nearest face), then outside.
fn surface_normal(ge: &mut GradEval, t: &Tape, p: DVec3, inward: DVec3) -> Option<DVec3> {
    let usable = |g: DVec3| g.try_normalize().filter(|n| n.is_finite());
    if let Some(n) = usable(ge.eval(t, p).1) {
        return Some(n);
    }
    for k in [1e-6, -1e-6, 1e-4, -1e-4] {
        if let Some(n) = usable(ge.eval(t, p + inward * k).1) {
            return Some(n);
        }
    }
    None
}

/// A crossing of the surface with a grid edge and the surface's unit
/// normal there (none where the field has no gradient).
type Crossing = (DVec3, Option<DVec3>);

/// The crossing on the edge from corner `c` of `cell` along axis `a`
/// (corner values `f0` at its start, `f1` at its end): the root of the
/// field and its normal with `qef`, the linear crossing without.
#[allow(clippy::too_many_arguments)]
fn edge_crossing(
    pe: &mut PointEval,
    ge: &mut GradEval,
    t: &Tape,
    grid: &Grid,
    start: [u32; 3],
    a: usize,
    (f0, f1): (f64, f64),
    qef: bool,
) -> Crossing {
    let p0 = grid.corner(start);
    let mut dir = DVec3::ZERO;
    dir[a] = grid.cell;
    if !qef {
        return (p0 + dir * crossing(f0, f1), None);
    }
    let p = p0 + dir * root(pe, t, p0, dir, f0, f1);
    // Towards the inside end of the edge first.
    let inward = if inside(f0) { -dir } else { dir };
    (p, surface_normal(ge, t, p, inward))
}

/// The vertices of one surface cell: one per patch, placed as the spec
/// says. `f` are the corner values, `crossings` the crossings on its
/// edges (where the corner values' signs differ).
#[allow(clippy::too_many_arguments)]
fn place_cell(
    cell: [u32; 3],
    t: &Tape,
    f: &[f64; 8],
    crossings: &[Crossing; 12],
    grid: &Grid,
    qef: bool,
    newton: usize,
    tables: &Tables,
    ge: &mut GradEval,
    stats: &mut ContourStats,
    out: &mut Vec<DVec3>,
    means: &mut Vec<DVec3>,
    beside: &mut Vec<(usize, DVec3)>,
) -> ([u8; 12], usize) {
    let (label, count) = patches(f, &tables.faces);
    if count == 0 {
        return (label, 0);
    }
    let h = grid.cell;
    let lo = grid.corner(cell);
    let hi = lo + DVec3::splat(h);
    // Per patch: the sum and number of its crossings, its planes.
    let mut sums = [(DVec3::ZERO, 0.0f64); 12];
    let mut planes = [Qef::default(); 12];
    // The crossing normals, by edge.
    let mut normals = [DVec3::ZERO; 12];
    for (e, (&l, &(p, normal))) in label.iter().zip(crossings).enumerate() {
        if l == NONE {
            continue;
        }
        let k = l as usize;
        sums[k].0 += p;
        sums[k].1 += 1.0;
        if let Some(normal) = normal {
            planes[k].add(p, normal);
            normals[e] = normal;
        }
    }
    let pulled = |ge: &mut GradEval, stats: &mut ContourStats, mut p: DVec3| {
        for _ in 0..newton {
            let (v, g) = gradient(ge, t, p, h);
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
        p
    };
    // The first-order distance of a point from the surface.
    let off = |ge: &mut GradEval, p: DVec3| {
        let (v, g) = gradient(ge, t, p, h);
        let len = g.length();
        if v.is_finite() && len.is_finite() && len > 1e-12 {
            v.abs() / len
        } else {
            f64::INFINITY
        }
    };
    // Tangent planes of different features (a wall and the side of the
    // box it is cut by) can meet where the surface is not, or far outside
    // the cell when they are nearly parallel: the first candidate in the
    // cell and on the surface is taken, keeping as many features as it
    // can. A true edge or corner lies on the surface already. Returns it,
    // or the candidate nearest the surface.
    //
    // On a curved side (a TPMS wall) the tangent planes of a crease meet a
    // little off the surface. A candidate that keeps two or more features
    // and lies near the surface is pulled onto it by Newton steps (staying
    // in `[a, b]`) before the candidates that drop a feature are tried:
    // those lie on one side, off the crease by up to half a cell.
    let onto = |ge: &mut GradEval, mut p: DVec3, a: DVec3, b: DVec3| {
        for _ in 0..2 {
            let (v, g) = gradient(ge, t, p, h);
            let g2 = g.length_squared();
            if !(v.is_finite() && g2.is_finite() && g2 > 1e-24) {
                break;
            }
            let next = (p - g * (v / g2)).clamp(a, b);
            if !next.is_finite() {
                break;
            }
            p = next;
        }
        p
    };
    // A pulled candidate and one that drops features are weighed by how
    // well they fit the tangent planes.
    let choose = |ge: &mut GradEval, q: &Qef| {
        let mut best: Option<(f64, DVec3)> = None;
        let mut pulled_best: Option<(f64, DVec3)> = None;
        for (x, features) in q.candidates(lo, hi) {
            let e = off(ge, x);
            if e <= QEF_OFF_SURFACE * h {
                return Ok(match pulled_best {
                    Some((fit, y)) if !features && fit < q.error(x) => y,
                    _ => x,
                });
            }
            if features && e <= QEF_PULL * h {
                let y = onto(ge, x, lo, hi);
                if off(ge, y) <= QEF_OFF_SURFACE * h {
                    let fit = q.error(y);
                    if pulled_best.is_none_or(|b| fit < b.0) {
                        pulled_best = Some((fit, y));
                    }
                }
            }
            if best.is_none_or(|b| e < b.0) {
                best = Some((e, x));
            }
        }
        pulled_best.map(|b| b.1).ok_or(best.map(|b| b.1))
    };
    for k in 0..count {
        let mean = sums[k].0 / sums[k].1;
        let mut qef_k = planes[k];
        let p = if qef {
            let mut chosen = choose(ge, &qef_k);
            // A feature can pass the cell without crossing its edges (a
            // crease beside a corner whose value is just outside): the
            // planes then miss it, and the vertex lies on one side's plane
            // a little off the surface. Its projection onto the surface
            // and the normal there are added as a plane, and the vertex is
            // placed again, while that brings it closer.
            for _ in 0..REFINE {
                let Ok(x) = chosen else { break };
                let (v, g) = gradient(ge, t, x, h);
                let g2 = g.length_squared();
                if !(v.is_finite() && g2.is_finite() && g2 > 1e-24) {
                    break;
                }
                let d = v.abs() / g2.sqrt();
                // Only a normal the crossings do not have is a missed
                // feature (a curved side alone also leaves its vertex a
                // little off the surface).
                let n = g / g2.sqrt();
                let new = (0..12)
                    .filter(|&e| label[e] as usize == k)
                    .all(|e| normals[e].dot(n).abs() < REFINE_COS);
                if d <= REFINE_FROM * h || !new {
                    break;
                }
                let mut more = qef_k;
                more.add(x - g * (v / g2), n);
                match choose(ge, &more) {
                    Ok(y) if off(ge, y) < d => {
                        qef_k = more;
                        chosen = Ok(y);
                    }
                    _ => break,
                }
            }
            match chosen {
                Ok(x) => x,
                Err(best) => {
                    // None is on the surface: the closest one, or the
                    // mean, pulled onto it.
                    stats.qef_fallbacks += 1;
                    let start = best.unwrap_or(mean);
                    let y = pulled(ge, stats, start);
                    let z = pulled(ge, stats, mean);
                    if off(ge, y) <= off(ge, z) {
                        y
                    } else {
                        z
                    }
                }
            }
        } else {
            pulled(ge, stats, mean)
        };
        if qef {
            // A crease that passes a neighbouring cell between its corners
            // (an acute edge, or one close to a grid plane) gives that cell
            // no crossings and no vertex, and this cell's vertex cannot
            // reach it: the mesh would cut the edge off there. A minimiser
            // just outside the cell that is on the surface and fits the
            // tangent planes far better is kept beside the vertex; the
            // mesher moves the vertex there when that cell has no vertex
            // of its own.
            let here = qef_k.error(p);
            if here > 1e-8 * h * h * qef_k.count() {
                let near = |x: &DVec3| {
                    x.cmpge(lo - DVec3::splat(h)).all() && x.cmple(hi + DVec3::splat(h)).all()
                };
                let outside = qef_k
                    .free_candidates()
                    .find(|x| !(x.cmpge(lo).all() && x.cmple(hi).all()) && near(x));
                if let Some(mut x) = outside {
                    let e = off(ge, x);
                    if e > QEF_OFF_SURFACE * h && e <= QEF_PULL * h {
                        let grown = DVec3::splat(h);
                        x = onto(ge, x, lo - grown, hi + grown);
                    }
                    if qef_k.error(x) < 0.25 * here && off(ge, x) <= QEF_OFF_SURFACE * h {
                        beside.push((out.len(), x));
                    }
                }
            }
        }
        let e = off(ge, p);
        if e.is_finite() {
            stats.max_vertex_error = stats.max_vertex_error.max(e);
        }
        out.push(p);
        means.push(mean);
    }
    (label, count)
}

/// The fixed tables of a cell.
struct Tables {
    faces: [([usize; 4], [usize; 4]); 6],
}

/// Cells handed to one worker at a time.
const CHUNK: usize = 2048;

/// Meshes the zero set of `tape` inside the spec's box.
///
/// The search, the corner values and the vertices are spread over the
/// cores ([`kangal_implicit::par`]); every corner is evaluated once, with the
/// tape of the first cell in search order that has it, and the pieces are
/// put back in search order, so the mesh is the same on one thread or
/// many. The quads are made last, in order.
pub fn contour(tape: &Tape, spec: &ContourSpec) -> Result<(MeshBody, ContourStats), MeshError> {
    let grid = Grid::around(spec.lo, spec.hi, spec.cell)?;
    let clipped = tape.clipped(spec.lo, spec.hi);
    let edges = cell_edges();
    let index = edge_index(&edges);
    let tables = Tables {
        faces: cell_faces(&index),
    };
    let mut stats = ContourStats::default();
    let qef = spec.placement == Placement::Qef;
    let newton = match spec.placement {
        Placement::Mean { newton } => newton,
        // The fallback of a minimiser that leaves its cell.
        Placement::Qef => 2,
    };
    let (found, search) = surface_cells_par(&clipped, &grid, &spec.limits)?;
    stats.cells = search.cells;
    stats.nodes = search.nodes;

    // Every corner once, owned by the first cell that has it.
    let mut corner_id: KeyMap<u32> = key_map(found.len() * 2);
    let mut owner: Vec<(u32, [u32; 3])> = Vec::with_capacity(found.len() * 2);
    let mut cell_corners: Vec<[u32; 8]> = Vec::with_capacity(found.len());
    for (ci, (cell, _)) in found.iter().enumerate() {
        let mut ids = [0u32; 8];
        for (c, id) in ids.iter_mut().enumerate() {
            let i = plus(*cell, offset(c));
            let next = owner.len() as u32;
            *id = *corner_id.entry(pack(i)).or_insert_with(|| {
                owner.push((ci as u32, i));
                next
            });
        }
        cell_corners.push(ids);
    }
    let values: Vec<f64> = par::map(owner.len().div_ceil(CHUNK), PointEval::new, |pe, k| {
        owner[k * CHUNK..((k + 1) * CHUNK).min(owner.len())]
            .iter()
            .map(|&(ci, i)| pe.eval(&found[ci as usize].1, grid.corner(i)))
            .collect::<Vec<f64>>()
    })
    .concat();
    stats.non_finite += values.iter().filter(|v| !v.is_finite()).count();

    // Every crossing once (an edge is shared by four cells), worked out
    // with the tape of the first cell in search order that has it.
    let mut edge_id = vec![u32::MAX; owner.len() * 3];
    let mut edge_owner: Vec<(u32, usize)> = Vec::with_capacity(found.len() * 2);
    for (ci, ids) in cell_corners.iter().enumerate() {
        for (e, &(c, a)) in edges.iter().enumerate() {
            let d = c | (1 << a);
            if inside(values[ids[c] as usize]) == inside(values[ids[d] as usize]) {
                continue;
            }
            let id = &mut edge_id[ids[c] as usize * 3 + a];
            if *id == u32::MAX {
                *id = edge_owner.len() as u32;
                edge_owner.push((ci as u32, e));
            }
        }
    }
    let crossings: Vec<Crossing> = par::map(
        edge_owner.len().div_ceil(CHUNK),
        || (PointEval::new(), GradEval::new()),
        |(pe, ge), k| {
            edge_owner[k * CHUNK..((k + 1) * CHUNK).min(edge_owner.len())]
                .iter()
                .map(|&(ci, e)| {
                    let (c, a) = edges[e];
                    let ids = &cell_corners[ci as usize];
                    let f = (values[ids[c] as usize], values[ids[c | (1 << a)] as usize]);
                    let (cell, t) = &found[ci as usize];
                    edge_crossing(pe, ge, t, &grid, plus(*cell, offset(c)), a, f, qef)
                })
                .collect::<Vec<Crossing>>()
        },
    )
    .concat();
    if qef {
        stats.non_finite += crossings.iter().filter(|x| x.1.is_none()).count();
    }

    // The vertices, cell by cell.
    type Part = (
        Vec<(u32, [u8; 12], u8)>,
        Vec<DVec3>,
        ContourStats,
        Vec<(usize, DVec3)>,
        Vec<DVec3>,
    );
    let parts: Vec<Part> = par::map(found.len().div_ceil(CHUNK), GradEval::new, |ge, k| {
        let mut part: Part = (
            Vec::new(),
            Vec::new(),
            ContourStats::default(),
            Vec::new(),
            Vec::new(),
        );
        for ci in k * CHUNK..((k + 1) * CHUNK).min(found.len()) {
            let (cell, t) = &found[ci];
            let ids = &cell_corners[ci];
            let f = ids.map(|id| values[id as usize]);
            let mut at = [(DVec3::ZERO, None); 12];
            for (e, &(c, a)) in edges.iter().enumerate() {
                if inside(f[c]) != inside(f[c | (1 << a)]) {
                    at[e] = crossings[edge_id[ids[c] as usize * 3 + a] as usize];
                }
            }
            let (label, count) = place_cell(
                *cell,
                t,
                &f,
                &at,
                &grid,
                qef,
                newton,
                &tables,
                ge,
                &mut part.2,
                &mut part.1,
                &mut part.4,
                &mut part.3,
            );
            if count > 0 {
                part.0.push((ci as u32, label, count as u8));
            }
        }
        part
    });
    let mut mesh = MeshBody::default();
    // Per surface cell: its first vertex and the patch of each edge.
    let mut patch_of: KeyMap<(u32, [u8; 12])> = key_map(found.len());
    let mut cells: Vec<(u32, [u32; 3])> = Vec::with_capacity(found.len());
    // Vertices with a place beside their cell: (vertex, place).
    let mut beside: Vec<(u32, DVec3)> = Vec::new();
    // The mass point of every vertex's crossings: where a vertex goes
    // when its own place folds its triangles.
    let mut means: Vec<DVec3> = Vec::with_capacity(found.len());
    for (list, positions, s, near, mean) in parts {
        let first = mesh.positions.len();
        means.extend(mean);
        beside.extend(near.into_iter().map(|(i, x)| ((first + i) as u32, x)));
        stats.non_finite += s.non_finite;
        stats.qef_fallbacks += s.qef_fallbacks;
        stats.max_vertex_error = stats.max_vertex_error.max(s.max_vertex_error);
        let mut at = 0usize;
        for (ci, label, count) in list {
            let cell = found[ci as usize].0;
            patch_of.insert(pack(cell), (mesh.positions.len() as u32, label));
            cells.push((ci, cell));
            mesh.positions
                .extend_from_slice(&positions[at..at + count as usize]);
            at += count as usize;
        }
    }

    let moved = move_beside(&mut mesh, &beside, &grid, &patch_of);
    let mut quads: Vec<[u32; 4]> = Vec::with_capacity(cells.len() * 2);

    for &(ci, cell) in &cells {
        let label = patch_of[&pack(cell)].1;
        for (e, &(c, a)) in edges.iter().enumerate() {
            if label[e] == NONE {
                continue;
            }
            let s = plus(cell, offset(c));
            let f0 = values[cell_corners[ci as usize][c] as usize];
            let (b, e2) = ((a + 1) % 3, (a + 2) % 3);
            if s[b] == 0 || s[e2] == 0 {
                return Err(MeshError::Inconsistent);
            }
            let mut sb = s;
            sb[b] -= 1;
            let mut se = s;
            se[e2] -= 1;
            let mut sbe = sb;
            sbe[e2] -= 1;
            // The vertex of the patch the edge belongs to in each of the
            // four cells around it.
            let mut quad = [0u32; 4];
            for (q, k) in quad.iter_mut().zip([s, sb, sbe, se]) {
                let &(base, of) = patch_of.get(&pack(k)).ok_or(MeshError::Inconsistent)?;
                let o = [s[0] - k[0], s[1] - k[1], s[2] - k[2]];
                let local = (o[0] | o[1] << 1 | o[2] << 2) as usize;
                let patch = of[index[local][a] as usize];
                if patch == NONE {
                    return Err(MeshError::Inconsistent);
                }
                *q = base + u32::from(patch);
            }
            // Every cell checks its edges (a skipped neighbour is an
            // error, never a hole); only the cell whose lowest corner
            // starts the edge emits it.
            if c != 0 {
                continue;
            }
            if !inside(f0) {
                quad.reverse();
            }
            quads.push(quad);
        }
    }
    // Each quad split in two, decided in parallel, put in order.
    let splits: Vec<bool> = par::map(quads.len().div_ceil(CHUNK), PointEval::new, |pe, k| {
        quads[k * CHUNK..((k + 1) * CHUNK).min(quads.len())]
            .iter()
            .map(|q| {
                along_first(
                    pe,
                    &clipped,
                    q.map(|i| mesh.positions[i as usize]),
                    spec.cell,
                )
            })
            .collect::<Vec<bool>>()
    })
    .concat();
    mesh.triangles.reserve(quads.len() * 2);
    for (quad, first) in quads.iter().zip(splits) {
        if first {
            mesh.triangles.push([quad[0], quad[1], quad[2]]);
            mesh.triangles.push([quad[0], quad[2], quad[3]]);
        } else {
            mesh.triangles.push([quad[0], quad[1], quad[3]]);
            mesh.triangles.push([quad[1], quad[2], quad[3]]);
        }
    }
    unfold(&mut mesh, &moved, &clipped);
    if spec.fix_folds {
        stats.folds = fix_folds(&mut mesh, Some(&means), &clipped, spec.cell);
    }
    stats.vertices = mesh.positions.len();
    stats.triangles = mesh.triangles.len();
    Ok((mesh, stats))
}

/// Whether the quad `p` (turned outward) is split along its diagonal 0–2
/// (else along 1–3).
///
/// Where the quad bends little, the diagonal whose triangles' normals agree
/// best. Where it bends (a crease, or a surface curved at the cell size),
/// the diagonal whose midpoint lies on the surface: a crease runs between
/// two of the vertices, and the other diagonal would cut it off by up to
/// half a cell (a saw-tooth along the edge). When both midpoints are about
/// as far from the surface, the normals decide.
fn along_first(pe: &mut PointEval, tape: &Tape, p: [DVec3; 4], cell: f64) -> bool {
    let agree = |i: usize, j: usize, k: usize, l: usize| {
        let n1 = (p[j] - p[i]).cross(p[k] - p[i]);
        let n2 = (p[k] - p[i]).cross(p[l] - p[i]);
        n1.normalize_or_zero().dot(n2.normalize_or_zero())
    };
    let (first, second) = (agree(0, 1, 2, 3), agree(1, 2, 3, 0));
    if first.min(second) < BENT {
        let e0 = pe.eval(tape, (p[0] + p[2]) * 0.5).abs();
        let e1 = pe.eval(tape, (p[1] + p[3]) * 0.5).abs();
        if e0.is_finite() && e1.is_finite() && (e0 - e1).abs() > 0.01 * cell {
            return e0 < e1;
        }
    }
    first >= second
}

/// The cosine of the angle between a split quad's halves above which it
/// counts as flat.
const BENT: f64 = 0.9;

/// Moves each vertex that has a place beside its cell
/// ([`place_cell`]) there when the cell holding that place has no vertex of
/// its own (a crease passes it between the corners). Returns the moved
/// vertices with their places in the cell, in order.
fn move_beside(
    mesh: &mut MeshBody,
    beside: &[(u32, DVec3)],
    grid: &Grid,
    patch_of: &KeyMap<(u32, [u8; 12])>,
) -> Vec<(u32, DVec3)> {
    let mut moved = Vec::new();
    for &(v, x) in beside {
        let rel = ((x - grid.origin) / grid.cell).floor();
        if !(rel.cmpge(DVec3::ZERO).all() && rel.is_finite()) {
            continue;
        }
        let at = [rel.x as u32, rel.y as u32, rel.z as u32];
        if patch_of.contains_key(&pack(at)) {
            continue;
        }
        moved.push((v, mesh.positions[v as usize]));
        mesh.positions[v as usize] = x;
    }
    moved
}

/// Puts back every moved vertex one of whose triangles then faces against
/// the field's gradient at its centre (a fold) where it did not with the
/// vertex in its cell, until none does.
fn unfold(mesh: &mut MeshBody, moved: &[(u32, DVec3)], tape: &Tape) {
    if moved.is_empty() {
        return;
    }
    let mut fan: HashMap<u32, Vec<u32>> = moved.iter().map(|&(v, _)| (v, Vec::new())).collect();
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for v in tri {
            if let Some(list) = fan.get_mut(v) {
                list.push(t as u32);
            }
        }
    }
    let mut ge = GradEval::new();
    let mut back = vec![false; moved.len()];
    // Each round puts at least one vertex back or ends.
    loop {
        let mut changed = false;
        for (k, &(v, home)) in moved.iter().enumerate() {
            if back[k] {
                continue;
            }
            let there = mesh.positions[v as usize];
            let folds = fan[&v].iter().any(|&t| {
                let tri = mesh.triangles[t as usize];
                let mut faces = |x: DVec3| {
                    let [a, b, c] = tri.map(|i| {
                        if i == v {
                            x
                        } else {
                            mesh.positions[i as usize]
                        }
                    });
                    let n = (b - a).cross(c - a);
                    let g = ge.eval(tape, (a + b + c) / 3.0).1;
                    n.dot(g) > 0.0
                };
                !faces(there) && faces(home)
            });
            if folds {
                mesh.positions[v as usize] = home;
                back[k] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}
