// SPDX-License-Identifier: AGPL-3.0-or-later
//! Projection of the spline and ellipse edges of a solid onto a sketch plane
//! (docs/design/sketch-projection.md, "Free edges").
//!
//! A projection is an affine map, so the image of a B-spline is the B-spline
//! through the projected control points. The sketch stores a spline by
//! interpolation points, so the element is the spline fitted to that image
//! (exact for the edge of a closed sketch spline seen square on). Seen
//! edge-on it is a line; an intersection curve is fitted by its points.

use super::project_conic;
use crate::curve_offset::FreeCurve;
use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;

/// How narrow, over its length, an image may be before it is seen edge-on.
const EDGE_ON: f64 = 1.0e-9;

/// The projection of `curve` over `t0..t1` (`closed`: a whole loop).
pub(super) fn project(
    plane: &Plane,
    curve: &Curve,
    [t0, t1]: [f64; 2],
    closed: bool,
) -> Result<SketchEntity, &'static str> {
    let image = match curve {
        Curve::Ellipse(e) => {
            return Ok(project_conic(
                plane,
                e.center,
                [e.x * e.a, e.y * e.b],
                [t0, t1],
                closed,
            ))
        }
        Curve::Spline(s) => s.curve.map_points(|q| plane.project(s.lift(q))),
        Curve::Bspline(c) => c.map_points(|p| plane.project(p)),
        // An intersection curve is known by its points only.
        _ => return super::fit::spline(&|t| plane.project(curve.eval(t)), [t0, t1], closed),
    };
    if edge_on(&image) {
        return super::fit::spline(&|t| plane.project(curve.eval(t)), [t0, t1], closed);
    }
    let periodic = image.is_periodic();
    let start = image.normalize(t0);
    FreeCurve::new(image, periodic)
        .copy(start, start + (t1 - t0), closed && periodic)
        .map_err(|_| "err_p3d_curve")
}

/// Do all control points lie on one line?
fn edge_on(curve: &BsplineCurve2) -> bool {
    let points = curve.points();
    let far = |from: DVec2| {
        points
            .iter()
            .copied()
            .max_by(|p, q| p.distance(from).total_cmp(&q.distance(from)))
            .unwrap_or(from)
    };
    let a = far(points[0]);
    let along = far(a) - a;
    let length = along.length();
    points
        .iter()
        .all(|p| along.perp_dot(*p - a).abs() <= EDGE_ON * length * length.max(1.0))
}

#[cfg(test)]
#[path = "free_edge_tests.rs"]
mod tests;
