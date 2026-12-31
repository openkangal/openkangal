// SPDX-License-Identifier: AGPL-3.0-or-later
//! The offset of a spline wall: an extrusion of a planar B-spline
//! (docs/design/shell.md §2).
//!
//! The parallel curve of a B-spline is no B-spline, but the offset of the
//! wall is still an extrusion along the same direction. The wall is written
//! exactly as a B-spline surface, offset by the one fit every free-form face
//! uses ([`BsplineSurface::offset`](crate::bspline::BsplineSurface::offset):
//! same parameters, within
//! [`OFFSET_TOLERANCE`](crate::bspline::OFFSET_TOLERANCE), refused at a
//! centre of curvature), and one row of it is the new profile. Keeping the
//! extrusion keeps the exact sections with planes, so the edges on caps stay
//! planar splines. An open profile is extended past its ends as far as the
//! fit goes, so the wall can grow to meet its neighbours' offsets.

use super::offset::SurfaceOffsetError;
use crate::bspline::OffsetFitError;
use crate::spline::PlanarSpline;
use crate::tol;
use glam::DVec2;

/// `wall` moved by `d` along its surface normal.
pub(super) fn offset_extrusion(
    wall: &PlanarSpline,
    d: f64,
) -> Result<PlanarSpline, SurfaceOffsetError> {
    if d.abs() <= tol::LINEAR {
        return Ok(wall.clone());
    }
    let unfitted =
        SurfaceOffsetError::Unsupported("the offset of a spline face could not be fitted");
    // The height only carries the profile; a unit of it keeps the patch
    // well shaped for the fit.
    let patch = wall.to_bspline([0.0, 1.0]).ok_or(unfitted)?;
    let moved = patch.offset(d).map_err(|e| match e {
        OffsetFitError::Vanishes { radius } => SurfaceOffsetError::Vanishes { radius },
        OffsetFitError::NotFitted { .. } => unfitted,
    })?;
    let row = moved.surface.iso(1, 0.5).map_err(|_| unfitted)?;
    let profile = row.map_points(|p| -> DVec2 { wall.local(p) });
    Ok(PlanarSpline::new(wall.frame, profile))
}

/// The radius of curvature of `wall` at parameter `u` of its profile.
pub(super) fn radius_at(wall: &PlanarSpline, u: f64) -> f64 {
    let [_, d1, d2] = wall.curve.ders(u);
    let turn = d1.perp_dot(d2).abs();
    if turn > 0.0 {
        d1.length().powi(3) / turn
    } else {
        f64::INFINITY
    }
}
