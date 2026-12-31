// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes a round at the foot of something runs over (docs/design/fillet.md §8):
//! the bore of a screw close to a rib. The round fills, so its tool would close
//! the mouth of the hole. The hole goes on through the round instead, as if it
//! were drilled last.

use super::{section, Element, DEPTHS};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::curve::Curve;
use crate::leave_out::is_hollow;
use crate::surface::Surface;

/// Places on the rim of a hole that are looked at.
const PLACES: usize = 64;

/// The walls of the round holes in the flat faces beside `el` whose rims a fill
/// of radius `r` reaches. Not those whose rim is rounded too (in `list`).
pub(super) fn run_over(solid: &Solid, el: &Element, list: &[EdgeId], r: f64) -> Vec<FaceId> {
    let mut out = Vec::new();
    if el.convex {
        return out;
    }
    let (p, t) = el.mid();
    let ball = section(solid, el, p, t, r, DEPTHS[0]);
    let reach = ball.ta.distance(p).max(ball.tb.distance(p));
    let own = &solid.edges[el.edge];
    for f in el.faces {
        let face = &solid.faces[f];
        if !matches!(face.surface, Surface::Plane(_)) {
            continue;
        }
        for rim in &face.loops {
            let Some(wall) = rim.first().and_then(|ce| hole_wall(solid, f, ce.edge)) else {
                continue;
            };
            let whole = (rim.iter()).all(|ce| hole_wall(solid, f, ce.edge) == Some(wall));
            if !whole || rim.iter().any(|ce| list.contains(&ce.edge)) || out.contains(&wall) {
                continue;
            }
            let reached = rim.iter().any(|ce| {
                let edge = &solid.edges[ce.edge];
                (0..PLACES).any(|k| {
                    let t = edge.t0 + (edge.t1 - edge.t0) * k as f64 / PLACES as f64;
                    let q = edge.eval(t);
                    let foot = own.curve.project_in(q, own.t0, own.t1);
                    own.curve.eval(foot).distance(q) < reach
                })
            });
            if reached {
                out.push(wall);
            }
        }
    }
    out
}

/// The cylinder on the other side of the circle `e` of the flat face `f`, when
/// it is the wall of a hole.
fn hole_wall(solid: &Solid, f: FaceId, e: EdgeId) -> Option<FaceId> {
    if !matches!(solid.edges[e].curve, Curve::Circle(_)) || is_hollow(solid, e) {
        return None;
    }
    let wall = solid.edge_faces(e).into_iter().find(|&g| g != f)?;
    let hollow = solid.faces[wall].reversed;
    (hollow && matches!(solid.faces[wall].surface, Surface::Cylinder(_))).then_some(wall)
}
