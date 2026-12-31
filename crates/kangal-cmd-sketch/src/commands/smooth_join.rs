// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arcs and splines that leave another element smoothly are made tangent to
//! it (docs/design/sketch-inference.md, "Tangent joints"): drawn from the end
//! of a line, an arc or a spline, or from a point along one, in its
//! direction. The same rule as the joints of a Profile, solver-checked.

use super::profile::smooth;
use crate::auto_constraint;
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// Points this close are one.
const MEET: f64 = 1.0e-7;

/// The directions a curve passes `p` in that continue to a new curve
/// leaving from there: out of its end, or both ways along it.
fn ways_on(curve: &SketchEntity, p: DVec2) -> Vec<DVec2> {
    if let Some((a, b)) = geom2::ends(curve) {
        if a.distance(p) <= MEET {
            // Arriving at its start: travelled backwards.
            return geom2::travel_dir(curve, true, true).into_iter().collect();
        }
        if b.distance(p) <= MEET {
            return geom2::travel_dir(curve, false, true).into_iter().collect();
        }
    }
    if matches!(curve, SketchEntity::Point { .. }) || geom2::distance(curve, p) > MEET {
        return Vec::new();
    }
    let span = geom2::param_span(curve);
    let (u, h) = (geom2::param(curve, p), 1.0e-6 * span);
    let along = geom2::point_at(curve, u + h) - geom2::point_at(curve, u - h);
    match along.try_normalize() {
        Some(d) => vec![d, -d],
        None => Vec::new(),
    }
}

/// Makes the new element `id` tangent to what its clicked ends `snaps` (its
/// own end, what the click snapped to) lie on, where it leaves in that
/// direction. `tol` is the snapping distance.
pub(super) fn add(sketch: &mut Sketch, id: ElementId, snaps: &[(Ref, Option<Ref>)], tol: f64) {
    let Some(curve) = sketch.element(id).map(|e| e.curve.clone()) else {
        return;
    };
    let Some((a, b)) = geom2::ends(&curve) else {
        return;
    };
    // How far a turn at an end reaches: over the whole arc, but in a spline
    // only to the point next to that end. There the leg to that point says
    // where the spline was meant to go as well as its own direction, which
    // the points farther on have turned.
    let next = match &curve {
        SketchEntity::Spline { points, .. } if points.len() > 1 => {
            let n = points.len();
            [Some(points[1]), Some(points[n - 2])]
        }
        _ => [None; 2],
    };
    for (own, target) in snaps {
        let Some(other) = target.and_then(|t| t.element()).filter(|e| *e != id) else {
            continue;
        };
        let (at, next, out) = match own.part {
            Part::Start => (a, next[0], geom2::travel_dir(&curve, false, false)),
            Part::End => (b, next[1], geom2::travel_dir(&curve, true, false)),
            _ => continue,
        };
        let Some(out) = out else {
            continue;
        };
        let reach = next.map_or(a.distance(b), |p| p.distance(at));
        let leg = next.and_then(|p| (p - at).try_normalize());
        // The clicked end may be shared: any element there may continue.
        let near: Vec<ElementId> = std::iter::once(other)
            .chain(sketch.elements.iter().map(|e| e.id).filter(|e| *e != other))
            .filter(|e| *e != id)
            .collect();
        for e in near {
            let Some(there) = sketch.element(e).map(|e| e.curve.clone()) else {
                continue;
            };
            // An element that only passes by is meant when it was clicked.
            let ends = geom2::ends(&there)
                .is_some_and(|(p, q)| p.distance(at) <= MEET || q.distance(at) <= MEET);
            if e != other && !ends {
                continue;
            }
            if ways_on(&there, at).iter().any(|d| {
                smooth(*d, out, reach, tol) || leg.is_some_and(|l| smooth(*d, l, reach, tol))
            }) {
                let kind = ConstraintKind::Tangent {
                    a: Ref::curve(e),
                    b: Ref::curve(id),
                    side: 1,
                };
                if auto_constraint::add(sketch, kind).is_some() {
                    break;
                }
            }
        }
    }
}
