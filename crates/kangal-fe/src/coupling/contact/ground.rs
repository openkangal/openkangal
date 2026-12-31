// SPDX-License-Identifier: AGPL-3.0-or-later
//! A few springs to the ground for each body that a contact may be all that
//! holds. They only serve to reduce the stiffness and are taken away again
//! exactly. Design: `docs/design/mesh-connections.md`, "Contact".

use super::condensed::Grounds;
use crate::coupling::vec3::{add_scaled, cross, dot, sub, V3};
use kangal_field::Mesh;
use kangal_linsolve::Csr;

/// Springs at three nodes far from each other of each of `bodies`: a mesh
/// and the number of its first node. `free` are the freedoms of the
/// unknowns, `stiffness` belongs to these.
pub(crate) fn grounds<'m>(
    bodies: impl Iterator<Item = (&'m Mesh, usize)>,
    free: &[usize],
    stiffness: &Csr,
) -> Grounds {
    let diagonal = stiffness.diagonal();
    let mut out = Grounds::new();
    for (mesh, first) in bodies {
        // The nodes that depend on no other ones.
        let whole = |(n, p): (usize, &V3)| {
            let at = free.binary_search(&(3 * (first + n))).ok()?;
            let all = free.get(at + 2) == Some(&(3 * (first + n) + 2));
            all.then_some((at, *p))
        };
        let nodes: Vec<(usize, V3)> = mesh.nodes.iter().enumerate().filter_map(whole).collect();
        for (at, _) in corners(&nodes) {
            out.extend([at, at + 1, at + 2].map(|i| (i, diagonal[i])));
        }
    }
    out
}

/// Three nodes that span the largest triangle, or nearly.
fn corners(nodes: &[(usize, V3)]) -> Vec<(usize, V3)> {
    let furthest = |how: &dyn Fn(V3) -> f64| {
        let far = nodes.iter().map(|n| (how(n.1), n));
        far.fold(None, |best: Option<(f64, &(usize, V3))>, x| match best {
            Some(b) if b.0 >= x.0 => Some(b),
            _ => Some(x),
        })
    };
    let square = |v: V3| dot(v, v);
    let count = nodes.len().max(1) as f64;
    let middle = nodes
        .iter()
        .fold([0.0; 3], |s, n| add_scaled(s, 1.0 / count, n.1));
    let mut out: Vec<(usize, V3)> = Vec::new();
    let first = furthest(&|p| square(sub(p, middle)));
    out.extend(first.map(|f| *f.1));
    if let Some(&(_, a)) = out.first() {
        let second = furthest(&|p| square(sub(p, a))).filter(|f| f.0 > 0.0);
        out.extend(second.map(|f| *f.1));
    }
    if let [(_, a), (_, b)] = out[..] {
        let along = sub(b, a);
        let third = furthest(&|p| square(cross(sub(p, a), along))).filter(|f| f.0 > 0.0);
        out.extend(third.map(|f| *f.1));
    }
    out
}
