// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface of revolution of a profile spline (and of an arc whose circle
//! reaches the axis, whose torus would run through itself), exact: the rational
//! tensor product of a circle about the axis and the spline
//! (docs/design/revolve.md). A child of [`crate::revolve`].
//!
//! `u` runs with the angle (its own parameter, not the angle itself), `v` is
//! the spline's parameter. A full turn is periodic in `u`; an end of the
//! spline on the axis is then a pole of the surface. A closed spline is
//! periodic in `v`.

use super::{Piece, RevolveError, Sweep};
use crate::bspline::{Bspline, BsplineCurve, BsplineCurve2};
use crate::bspline::{BsplineSurface, SurfaceError};
use crate::profile::arc_sweep;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// Points between the ends of a spline at which it must stay off the axis.
const OFF_AXIS: usize = 256;
/// An arc that ends on the axis at less than this angle to it (radians) runs
/// along it there.
const ALONG: f64 = 1e-3;

/// The piece of the meridian that profile curve `src`, a spline, makes, run
/// the way of its loop; refused where it reaches the axis between its ends.
pub(super) fn spline_piece(
    curve: &BsplineCurve2,
    reversed: bool,
    to_rh: &impl Fn(DVec2) -> DVec2,
    src: usize,
) -> Result<Piece, RevolveError> {
    let c = curve.map_points(to_rh);
    let c = if reversed { c.reversed() } else { c };
    let [a, b] = c.domain();
    let inside = |k: usize| c.eval(a + (b - a) * k as f64 / OFF_AXIS as f64);
    if c.bbox().0.x < -tol::LINEAR || (1..OFF_AXIS).any(|k| inside(k).x <= tol::LINEAR) {
        return Err(RevolveError::CrossesAxis { curve: src });
    }
    Ok(Piece::Spline(Arc::new(c)))
}

/// The arc from `a` to `b` of the circle of radius `rho` round `c`, as a
/// rational curve: for a circle that reaches the axis while the arc stays
/// clear of it or ends on it (a barrel, a lens, a pointed tip). `None` where
/// the arc touches the axis between its ends, or ends there running along it:
/// what it sweeps would be pinched to a point.
pub(super) fn arc_piece(
    [a, b]: [DVec2; 2],
    c: DVec2,
    rho: f64,
    ccw: bool,
) -> Option<BsplineCurve2> {
    let (from, to) = if ccw { (a, b) } else { (b, a) };
    let low = c - DVec2::X * rho;
    let sweep = arc_sweep(c, from, to);
    let runs_along = |q: DVec2| q.x == 0.0 && (q.y - c.y).abs() <= ALONG * rho;
    let touches = low.x <= tol::LINEAR && arc_sweep(c, from, low) < sweep;
    if touches && low.distance(from) > ALONG * rho && low.distance(to) > ALONG * rho
        || runs_along(a)
        || runs_along(b)
    {
        return None;
    }
    let start = (from - c).to_angle();
    let arc: BsplineCurve2 =
        Bspline::circle_arc(c, DVec2::X, DVec2::Y, rho, start, start + sweep).ok()?;
    // Its ends are the corners of the profile, those on the axis exactly.
    let last = arc.points().len() - 1;
    let arc = arc.map_points_indexed(|i, q| match i {
        0 => from,
        _ if i == last => to,
        _ => q,
    });
    Some(if ccw { arc } else { arc.reversed() })
}

/// The spline of the meridian in the half-plane at angle `th`.
pub(super) fn lifted(sw: &Sweep, c: &BsplineCurve2, th: f64) -> BsplineCurve {
    c.map_points(|q| sw.point(q, th))
}

/// The surface the spline `c` of the meridian sweeps.
pub(super) fn surface(sw: &Sweep, c: &BsplineCurve2) -> Result<Surface, SurfaceError> {
    let knots = |error| SurfaceError::Knots { dir: 0, error };
    // A part of a turn that reaches the axis lies on the whole surface, as on
    // a sphere: only that one has its pole.
    let full = sw.angle >= TAU || c.start().x == 0.0 || c.end().x == 0.0;
    let circle: BsplineCurve2 = if full {
        Bspline::ellipse_closed(DVec2::ZERO, DVec2::X, DVec2::Y, 0.0)
    } else {
        Bspline::circle_arc(DVec2::ZERO, DVec2::X, DVec2::Y, 1.0, 0.0, sw.angle)
    }
    .map_err(knots)?;
    let count = [circle.points().len(), c.points().len()];
    let mut points: Vec<DVec3> = Vec::with_capacity(count[0] * count[1]);
    let mut weights = Vec::with_capacity(count[0] * count[1]);
    for (i, e) in circle.points().iter().enumerate() {
        for (j, m) in c.points().iter().enumerate() {
            points.push(sw.f.origin + (sw.f.x * e.x + sw.f.y * e.y) * m.x + sw.f.z * m.y);
            weights.push(circle.weight(i) * c.weight(j));
        }
    }
    BsplineSurface::new_periodic(
        [circle.degree(), c.degree()],
        [circle.knots().to_vec(), c.knots().to_vec()],
        count,
        points,
        Some(weights),
        [full, c.is_periodic()],
    )
    .map(|s| Surface::Bspline(Arc::new(s)))
}

#[cfg(test)]
#[path = "revolve_spline_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "revolve_poles_tests.rs"]
mod poles_tests;
