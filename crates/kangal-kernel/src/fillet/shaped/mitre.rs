// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two fillets that meet at a corner whose third edge stays sharp: both run
//! on to the plane between them and share the edge there
//! (docs/design/fillet-setback.md §2).

use super::super::general::GeneralError;
use super::cutter::{Cutter, Patch};
use super::ribbon::OpenEnd;
use crate::brep::{Face, Solid, VertexId};
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// Places the two ends of the fillets are compared at.
const PLACES: usize = 9;

const APART: GeneralError = GeneralError::Unsupported("the two fillets that meet here differ, so they do not meet in one curve while the third edge of the corner stays sharp: fillet that edge too, or give both the same size");

/// The plane between two edges that leave vertex `v` in the directions
/// `out`, as a face; `None` when they run the same way.
pub(super) fn between(solid: &Solid, v: VertexId, out: [DVec3; 2]) -> Option<Face> {
    let n = (out[0] - out[1]).try_normalize()?;
    let x = n.any_orthonormal_vector();
    Some(Face {
        surface: Surface::Plane(Plane {
            origin: solid.vertices[v],
            x,
            y: n.cross(x),
        }),
        reversed: false,
        loops: Vec::new(),
    })
}

/// Lets both fillets end on one edge: the loops of `patches` that run along
/// the second's take the first's.
pub(super) fn join(
    cutter: &Cutter,
    [a, b]: [&OpenEnd; 2],
    patches: &mut [Patch],
) -> Result<(), GeneralError> {
    let turned = if a.v == b.v {
        false
    } else if a.v == [b.v[1], b.v[0]] {
        true
    } else {
        return Err(APART);
    };
    let [first, second] = [a.edge, b.edge].map(|e| &cutter.out.edges[e]);
    let apart = (1..PLACES).any(|i| {
        let t = second.t0 + (second.t1 - second.t0) * i as f64 / PLACES as f64;
        let p = second.eval(t);
        let on = first.curve.project_in(p, first.t0, first.t1);
        first.eval(on).distance(p) > 0.5 * tol::LINEAR
    });
    if apart {
        return Err(APART);
    }
    for ce in patches.iter_mut().flat_map(|p| &mut p.loops).flatten() {
        if ce.edge == b.edge {
            ce.edge = a.edge;
            ce.reversed ^= turned;
        }
    }
    Ok(())
}
