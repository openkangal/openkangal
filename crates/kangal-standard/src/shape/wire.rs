// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round wire bent along a curve: hooks and legs of springs.

use super::body::{failed, Body};
use super::circle;
use crate::family::Refusal;
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::{BsplineCurve, Interpolation};
use kangal_kernel::geom::Plane;
use kangal_kernel::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec};
use std::sync::Arc;

/// A smooth curve through `points` with these directions at its ends.
pub fn curve(points: &[DVec3], [from, to]: [DVec3; 2]) -> Result<PathSeg, Refusal> {
    let ends = Interpolation {
        start_tangent: Some(from),
        end_tangent: Some(to),
        ..Interpolation::default()
    };
    let curve = BsplineCurve::interpolate(points, &ends).map_err(failed)?;
    Ok(PathSeg::Curve(Arc::new(curve)))
}

/// Wire of diameter `wire` along `segs`, which start at `start` in the
/// direction `along`.
pub fn bent(
    piece: u32,
    segs: Vec<PathSeg>,
    (start, along): (DVec3, DVec3),
    wire: f64,
) -> Result<Body, Refusal> {
    let along = along.normalize();
    let x = along.any_orthonormal_vector();
    let plane = Plane {
        origin: start,
        x,
        y: along.cross(x),
    };
    let section = circle(DVec2::ZERO, 0.5 * wire);
    let path = CenterCurve {
        segs,
        closed: false,
    };
    let spec = SweepSpec::new(Control::KeepAngle);
    let swept = sweep(&plane, &[section], &path, &spec).map_err(failed)?;
    Ok(Body::of_one_piece(piece, swept.solid))
}
