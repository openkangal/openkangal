// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections swept along a helix about the axis Z: threads and springs.

use super::body::{failed, Body};
use crate::family::Refusal;
use glam::DVec3;
use kangal_kernel::bspline::{BsplineCurve, Interpolation};
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::Region;
use kangal_kernel::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec};
use std::sync::Arc;

/// Points of the curve per turn.
const PER_TURN: f64 = 48.0;

/// `section`, in (radius, z), carried along the curve of `turns` turns at
/// `radius` whose height at an angle in turns `rise` tells; the section
/// stands where the curve starts.
pub fn swept_along(
    piece: u32,
    section: Region,
    radius: f64,
    turns: f64,
    rise: impl Fn(f64) -> f64,
) -> Result<Body, Refusal> {
    let at = |t: f64| {
        let (sin, cos) = (std::f64::consts::TAU * t).sin_cos();
        DVec3::new(radius * cos, radius * sin, rise(t))
    };
    let slope = |t: f64| {
        let h = 1e-6;
        (at(t + h) - at(t - h)) / (2.0 * h)
    };
    let n = ((turns * PER_TURN).ceil() as usize).max(8);
    let points: Vec<DVec3> = (0..=n).map(|k| at(turns * k as f64 / n as f64)).collect();
    let ends = Interpolation {
        start_tangent: Some(slope(0.0)),
        end_tangent: Some(slope(turns)),
        ..Interpolation::default()
    };
    let curve = BsplineCurve::interpolate(&points, &ends).map_err(failed)?;
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(Arc::new(curve))],
        closed: false,
    };
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let spec = SweepSpec::new(Control::Pulling(DVec3::Z));
    let swept = sweep(&plane, &[section], &path, &spec).map_err(failed)?;
    Ok(Body::of_one_piece(piece, swept.solid))
}
