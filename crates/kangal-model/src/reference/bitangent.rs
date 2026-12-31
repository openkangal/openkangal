// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines tangent to two circles, or to a circle through a point
//! (docs/design/features.md §16, Line type Bi-tangent).
//!
//! In the plane of the circles a line is `n . x = d` with a unit normal
//! `n`. It touches both circles when the centres lie `r1` and `s r2` from
//! it, `s = 1` with both on one side of it, `s = -1` with it between them:
//! `n . (c2 - c1) = r1 - s r2`. That fixes the angle between `n` and the
//! line of the centres, to either side of which `n` may lean. A point is a
//! circle without a radius.

use super::curve_item::turn_within;
use super::EPS;
use glam::DVec3;
use kangal_kernel::curve::Circle;

/// How far the centre of one circle may lie from the plane of the other.
const OFF_PLANE: f64 = 1e-6;

/// What a line touches: a circle or a part of one, or a point.
#[derive(Clone, Copy, Debug)]
pub(super) enum Touched {
    Point(DVec3),
    Arc { circle: Circle, t0: f64, t1: f64 },
}

impl Touched {
    fn centre(&self) -> DVec3 {
        match self {
            Touched::Point(p) => *p,
            Touched::Arc { circle, .. } => circle.center,
        }
    }

    fn radius(&self) -> f64 {
        match self {
            Touched::Point(_) => 0.0,
            Touched::Arc { circle, .. } => circle.radius,
        }
    }

    fn normal(&self) -> Option<DVec3> {
        match self {
            Touched::Point(_) => None,
            Touched::Arc { circle, .. } => Some(circle.x.cross(circle.y)),
        }
    }

    /// Is `p` of the whole circle on the part there is?
    fn has(&self, p: DVec3) -> bool {
        match self {
            Touched::Point(_) => true,
            Touched::Arc { circle, t0, t1 } => turn_within(circle, p, *t0, *t1).is_some(),
        }
    }
}

/// The two places each tangent line touches `first` and `second` at: with
/// both on one side of the line before those with the line between them.
pub(super) fn tangents(
    first: &Touched,
    second: &Touched,
) -> Result<Vec<(DVec3, DVec3)>, &'static str> {
    let normal = first.normal().or(second.normal());
    let normal = normal.ok_or("err_line_tangent_circle")?;
    let across = second.centre() - first.centre();
    let turned = |n: DVec3| n.cross(normal).length() > OFF_PLANE;
    if across.dot(normal).abs() > OFF_PLANE || second.normal().is_some_and(turned) {
        return Err("err_line_tangent_plane");
    }
    let between = across.reject_from_normalized(normal);
    let distance = between.length();
    // One centre: no line touches both circles, or every tangent does.
    if distance <= EPS {
        return Err("err_line_tangent_none");
    }
    let along = between / distance;
    let aside = normal.cross(along);
    let (r1, r2) = (first.radius(), second.radius());
    let sides: &[f64] = if r1 == 0.0 || r2 == 0.0 {
        &[1.0]
    } else {
        &[1.0, -1.0]
    };
    let mut out = Vec::new();
    for side in sides {
        let lean = (r1 - side * r2) / distance;
        let rest = 1.0 - lean * lean;
        // Circles that touch, or lie in each other: no two places.
        if rest <= EPS {
            continue;
        }
        for to in [1.0, -1.0] {
            let n = along * lean + aside * (to * rest.sqrt());
            let a = first.centre() + n * r1;
            let b = second.centre() + n * (side * r2);
            if first.has(a) && second.has(b) {
                out.push((a, b));
            }
        }
    }
    if out.is_empty() {
        return Err("err_line_tangent_none");
    }
    Ok(out)
}

#[cfg(test)]
#[path = "bitangent_tests.rs"]
mod tests;
