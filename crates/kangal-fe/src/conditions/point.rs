// SPDX-License-Identifier: AGPL-3.0-or-later
//! A force at a node or at any point of the part. Design:
//! `docs/design/fe-conditions.md`. Stress under a point force grows without
//! limit as the mesh gets finer; displacement away from it does not.

use super::quadrature::local_map;
use super::vector::{add, finite, norm, scale, solve3, sub, V3};
use super::{position, solids, ConditionError, LoadVector};
use crate::element::{shape, solid_of};
use kangal_field::solid::{self, MOST_NODES};
use kangal_field::{ElementType, Mesh};

/// How far outside an element (in its local coordinates) a point may be and
/// still belong to it: a point of a curved face is a little outside the
/// flat faces of linear elements.
const OUTSIDE: f64 = 0.1;

/// `force` (N) at a node.
pub fn force_at_node(
    mesh: &Mesh,
    node: u32,
    force: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    position(mesh, node)?;
    let mut out = LoadVector::zero(mesh);
    out.push(node, force);
    out.checked("the force")
}

/// `force` (N) at `point`, given to the nodes of the element there by its
/// shape functions, so force and moment are exact.
pub fn force_at_point(
    mesh: &Mesh,
    point: [f64; 3],
    force: [f64; 3],
) -> Result<LoadVector, ConditionError> {
    if !finite(point) {
        return Err(ConditionError::BadValue("the point"));
    }
    let block = solids(mesh)?;
    // (how far outside, element, shape functions)
    let mut best: Option<(f64, usize, [f64; MOST_NODES])> = None;
    for (e, ty, conn) in block.all() {
        let Some(local) = local_point(mesh, ty, conn, point) else {
            continue;
        };
        let outside = (-solid::depth(ty, local)).max(0.0);
        if outside <= OUTSIDE && best.is_none_or(|b| outside < b.0) {
            best = Some((outside, e, shape(ty, local).0));
        }
        if outside == 0.0 {
            break;
        }
    }
    let (_, e, n) = best.ok_or(ConditionError::PointOutside)?;
    let mut out = LoadVector::zero(mesh);
    for (&node, n) in block.element(e).iter().zip(n) {
        out.push(node, scale(force, n));
    }
    out.checked("the force")
}

/// The local coordinates of `point` in an element, by Newton steps; `None`
/// when it is far from the element.
fn local_point(mesh: &Mesh, ty: ElementType, conn: &[u32], point: V3) -> Option<V3> {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for &n in conn {
        for (k, x) in mesh.nodes[n as usize].into_iter().enumerate() {
            lo[k] = lo[k].min(x);
            hi[k] = hi[k].max(x);
        }
    }
    let size = norm(sub(hi, lo));
    // The margin also covers a curved edge bulging over its nodes.
    if (0..3).any(|k| point[k] < lo[k] - 0.2 * size || point[k] > hi[k] + 0.2 * size) {
        return None;
    }
    if !ty.is_tet() {
        return solid_of(ty, &mesh.nodes, conn).find(point);
    }
    let mut p = [0.25; 3];
    for _ in 0..30 {
        let (n, dn) = shape(ty, p);
        let (x, j) = local_map(mesh, conn, &n, &dn);
        let miss = sub(point, x);
        if norm(miss) <= 1e-12 * size.max(norm(point)) {
            return Some(p);
        }
        // `j` has the derivatives as rows; the step needs them as columns.
        let columns = [0, 1, 2].map(|i| [j[0][i], j[1][i], j[2][i]]);
        p = add(p, solve3(&columns, miss)?);
        if norm(p) > 10.0 {
            return None;
        }
    }
    None
}
