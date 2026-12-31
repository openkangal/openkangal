// SPDX-License-Identifier: AGPL-3.0-or-later
//! Making a watertight mesh a 2-manifold without moving a vertex
//! (docs/design/implicit-core.md §11, "Manifold repair").
//!
//! A dual mesher puts one vertex in each cell, so where two parts of the
//! shape pass through one cell (a thin gap, two walls touching) the mesh is
//! still closed and oriented, but an edge may carry four triangles and a
//! vertex two fans. The repair keeps every triangle and position:
//!
//! - around an edge used by more than two triangles, each triangle is paired
//!   with its neighbour across the material wedge it bounds (sorted by angle
//!   around the edge), so the pieces that only touch there part;
//! - every vertex whose triangles then form several fans is copied, one copy
//!   per further fan.
//!
//! The result has coincident vertices where pieces touch: they touch, they
//! are not joined, which is what a printer or a boolean needs.
//!
//! An edge that two sheets of one connected surface both run along (each
//! end a single fan passing it twice) cannot be parted by copies: such an
//! edge gets a new vertex inside it for each extra sheet.

use crate::body::{edge_key, MeshBody, Sets};
use glam::DVec3;

/// What [`make_manifold`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repair {
    /// Edges with more than two triangles that were paired apart.
    pub edges_split: usize,
    /// Vertices copied (one per extra fan).
    pub vertices_split: usize,
    /// Vertices added inside an edge that two sheets of one connected
    /// surface both run along (one per extra sheet).
    pub edges_parted: usize,
}

/// Pairs the triangles around the edge `key` (forward uses `fwd`, backward
/// `bwd`) across their material wedges; `None` when they do not alternate
/// as a closed mesh's do.
fn pair_around(
    mesh: &MeshBody,
    key: (u32, u32),
    fwd: &[u32],
    bwd: &[u32],
) -> Option<Vec<(u32, u32)>> {
    let a = mesh.positions[key.0 as usize];
    let b = mesh.positions[key.1 as usize];
    let axis = (b - a).try_normalize()?;
    let u = axis.any_orthonormal_vector();
    let w = axis.cross(u);
    // (angle of the triangle's third vertex around the axis, triangle,
    // whether its outward normal points towards growing angles).
    let mut around: Vec<(f64, u32, bool)> = Vec::with_capacity(fwd.len() + bwd.len());
    for &t in fwd.iter().chain(bwd) {
        let tri = mesh.triangles[t as usize];
        let c = tri.iter().find(|&&v| v != key.0 && v != key.1)?;
        let p = mesh.positions[*c as usize] - a;
        let r = p - axis * p.dot(axis);
        let angle = r.dot(w).atan2(r.dot(u));
        let [p0, p1, p2] = mesh.corners(&tri)?;
        let n = (p1 - p0).cross(p2 - p0);
        let radial = r.try_normalize()?;
        // The direction of growing angle at the triangle.
        let grow = axis.cross(radial);
        around.push((angle, t, n.dot(grow) > 0.0));
    }
    around.sort_by(|x, y| x.0.total_cmp(&y.0));
    let n = around.len();
    let mut partner: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        // The material lies against the normal: towards smaller angles when
        // the normal points to growing ones.
        let j = if around[i].2 {
            (i + n - 1) % n
        } else {
            (i + 1) % n
        };
        // The partner must face the other way across the same wedge.
        if around[j].2 == around[i].2 {
            return None;
        }
        partner[i] = Some(j);
    }
    let mut pairs = Vec::with_capacity(n / 2);
    for i in 0..n {
        let j = partner[i]?;
        if partner[j] != Some(i) {
            return None;
        }
        if i < j {
            pairs.push((around[i].1, around[j].1));
        }
    }
    Some(pairs)
}

/// Makes a watertight mesh a 2-manifold by pairing over-used edges and
/// splitting vertices with several fans. Returns what it did; a mesh that
/// is not watertight is left as it is (the repair cannot close holes).
pub fn make_manifold(mesh: &mut MeshBody) -> Repair {
    let mut repair = Repair::default();
    let top = mesh.topology();
    if !top.is_watertight() || top.is_manifold() {
        return repair;
    }
    let uses = mesh.edge_uses();
    let mut sets = Sets::new(mesh.triangles.len() * 3);
    // By key: a fixed order.
    for (key, fwd, bwd) in uses.iter() {
        if fwd.len() == 1 && bwd.len() == 1 {
            mesh.join(&mut sets, fwd[0], bwd[0], key);
            continue;
        }
        repair.edges_split += 1;
        let pairs = pair_around(mesh, key, fwd, bwd).unwrap_or_else(|| {
            // Not alternating (a fold of zero area): pair in order.
            fwd.iter().copied().zip(bwd.iter().copied()).collect()
        });
        for (t1, t2) in pairs {
            mesh.join(&mut sets, t1, t2, key);
        }
    }
    let fans = mesh.fans(&mut sets);
    // Every fan after a vertex's first gets a copy of the vertex.
    let mut copy_of: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for (i, &(v, root)) in fans.iter().enumerate() {
        if i > 0 && fans[i - 1].0 == v {
            copy_of.insert(root, mesh.positions.len() as u32);
            mesh.positions.push(mesh.positions[v as usize]);
            repair.vertices_split += 1;
        }
    }
    if !copy_of.is_empty() {
        for ti in 0..mesh.triangles.len() {
            for k in 0..3 {
                let root = sets.find(ti as u32 * 3 + k as u32);
                if let Some(&nv) = copy_of.get(&root) {
                    mesh.triangles[ti][k] = nv;
                }
            }
        }
    }
    // A triangle split for one edge may stand on another: a few rounds.
    for _ in 0..4 {
        let n = part_edges(mesh);
        repair.edges_parted += n;
        if n == 0 {
            break;
        }
    }
    repair
}

/// Parts the edges still used by more than two triangles once touching
/// pieces are apart: two sheets of one connected surface running along the
/// same edge (a dual mesh makes this where two neighbouring cells both
/// join the two crossings of their shared face, through the cell). Copying
/// the ends cannot help there: each end has a single fan that passes the
/// edge twice. Every pair of triangles after the first (paired across
/// their material wedge, as above) gets a vertex of its own inside the
/// edge, set a little towards that pair's far corners so it is its own
/// point, and both triangles are split there. No vertex moves.
fn part_edges(mesh: &mut MeshBody) -> usize {
    let uses = mesh.edge_uses();
    let mut added = 0;
    for (key, fwd, bwd) in uses.iter().filter(|(_, f, b)| f.len() + b.len() > 2) {
        let pairs = pair_around(mesh, key, fwd, bwd)
            .unwrap_or_else(|| fwd.iter().copied().zip(bwd.iter().copied()).collect());
        for &(t1, t2) in pairs.iter().skip(1) {
            let (a, b) = (
                mesh.positions[key.0 as usize],
                mesh.positions[key.1 as usize],
            );
            let far = |t: u32| {
                let tri = mesh.triangles[t as usize];
                tri.iter()
                    .copied()
                    .find(|&v| v != key.0 && v != key.1)
                    .map(|v| mesh.positions[v as usize])
            };
            let (Some(c1), Some(c2)) = (far(t1), far(t2)) else {
                continue;
            };
            let mid = (a + b) * 0.5;
            let m = mid + ((c1 + c2) * 0.5 - mid) * 0.2;
            let mi = mesh.positions.len() as u32;
            mesh.positions.push(m);
            for t in [t1, t2] {
                let tri = mesh.triangles[t as usize];
                // The corner where the edge starts, along the triangle.
                let Some(k) = (0..3).find(|&k| {
                    let (p, q) = (tri[k], tri[(k + 1) % 3]);
                    edge_key(p, q) == key
                }) else {
                    continue;
                };
                let (p, q, r) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
                mesh.triangles[t as usize] = [p, mi, r];
                mesh.triangles.push([mi, q, r]);
            }
            added += 1;
        }
    }
    added
}

/// Welds vertices closer than `tol` (a mesh read from triangles).
pub fn weld(soup: &[[DVec3; 3]], tol: f64) -> MeshBody {
    let mut mesh = MeshBody::default();
    let mut index: std::collections::HashMap<[i64; 3], u32> = std::collections::HashMap::new();
    let q = |p: DVec3| {
        let s = p / tol.max(f64::MIN_POSITIVE);
        [s.x.round() as i64, s.y.round() as i64, s.z.round() as i64]
    };
    for tri in soup {
        let mut t = [0u32; 3];
        for (k, p) in tri.iter().enumerate() {
            t[k] = *index.entry(q(*p)).or_insert_with(|| {
                mesh.positions.push(*p);
                mesh.positions.len() as u32 - 1
            });
        }
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            mesh.triangles.push(t);
        }
    }
    mesh
}
