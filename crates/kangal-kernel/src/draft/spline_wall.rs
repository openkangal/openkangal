// SPDX-License-Identifier: AGPL-3.0-or-later
//! The draft of a spline wall (docs/design/draft_angle.md §1.1): an
//! extrusion of a planar curve along the pulling direction, the wall of
//! most housings with a styled outline.
//!
//! At height `h` over the neutral plane the drafted wall is the neutral
//! curve moved by `h·tan(angle)` into the material, along its normals: every
//! point keeps the draft angle with the pulling direction. The parallel
//! curves of a B-spline are no B-splines, so the surface is fitted, linear
//! along the height and within
//! [`OFFSET_TOLERANCE`](crate::bspline::OFFSET_TOLERANCE), and extended past
//! the ends of an open outline as far as the wall goes, so that it can grow
//! to meet its neighbours.

use crate::bspline::{BsplineSurface, FitTarget, KnotSpace, OFFSET_DEGREE, OFFSET_TOLERANCE};
use crate::geom::Plane;
use crate::spline::PlanarSpline;
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Why a spline wall cannot be drafted.
pub(super) enum NoDraft {
    Unsupported(&'static str),
    /// The wall would fold: a round of the outline is smaller than the
    /// distance the wall moves there.
    Folds,
}

/// The least `1 − d·κ` anywhere on the wall.
const FOLD_MARGIN: f64 = 0.02;
/// Samples per knot span of the outline for the fold check.
const SAMPLES: usize = 8;

/// The wall `wall` (outward where `sigma` is 1, else against its surface
/// normal) drafted by `angle` about `neutral` for the unit direction `pull`,
/// over the heights `span` along its extrusion direction.
pub(super) fn drafted(
    wall: &PlanarSpline,
    sigma: f64,
    angle: f64,
    neutral: &Plane,
    pull: DVec3,
    span: [f64; 2],
) -> Result<Surface, NoDraft> {
    let z = wall.frame.z;
    if z.cross(pull).length() > 1e-9 {
        return Err(NoDraft::Unsupported(
            "the spline wall does not run along the pulling direction",
        ));
    }
    if z.cross(neutral.normal().normalize()).length() > 1e-9 {
        return Err(NoDraft::Unsupported(
            "the neutral element is not square to the spline wall",
        ));
    }
    let unfitted = NoDraft::Unsupported("the draft of the spline wall could not be fitted");
    // Heights along `z` over the neutral plane, and the way the wall moves
    // along its surface normal per unit of them.
    let h0 = (neutral.origin - wall.frame.origin).dot(z);
    let slope = -sigma * angle.tan() * z.dot(pull).signum();
    let room = 0.25 * (span[1] - span[0]) + 1.0;
    let (lo, hi) = (span[0] - room, span[1] + room);
    let Some(patch) = wall.to_bspline([0.0, 1.0]) else {
        return Err(unfitted);
    };
    // The outline's normal, as the surface's at every height.
    let at = |u: f64| {
        (
            patch.eval(DVec2::new(u, 0.0)),
            patch.normal(DVec2::new(u, 0.0)),
        )
    };
    let curvature = |u: f64| {
        let [_, d1, d2] = wall.curve.ders(u);
        d1.perp_dot(d2) / d1.length().powi(3)
    };
    let own = patch.space(0);
    let base = own.elevated(own.degree().max(OFFSET_DEGREE), 1);
    let sv = KnotSpace::uniform(1, lo, hi, 1, false)
        .map_err(|_| NoDraft::Unsupported("the draft of the spline wall could not be fitted"))?;
    // The curve's normal is to the right of its direction (`d1 × z`), its
    // centre of curvature to the left where the curvature is positive.
    let folds = |a: f64, b: f64| {
        let n = SAMPLES * wall.curve.knots().len();
        (0..=n).any(|i| {
            let k = curvature(a + (b - a) * i as f64 / n as f64);
            span.iter()
                .any(|v| 1.0 + slope * (v - h0) * k < FOLD_MARGIN)
        })
    };
    let [a, b] = wall.domain();
    if folds(a, b) {
        return Err(NoDraft::Folds);
    }
    let point = |uv: DVec2| {
        let (p, n) = at(uv.x);
        p + z * uv.y + n * (slope * (uv.y - h0))
    };
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    for part in [1.0, 0.25, 0.0] {
        let e = part * patch.extension(0);
        if folds(a - e, b + e) {
            continue;
        }
        let su = base.extended(e, e);
        if let Ok(fit) = BsplineSurface::approximate(&target, su, sv.clone(), OFFSET_TOLERANCE) {
            return Ok(Surface::Bspline(Arc::new(fit.surface)));
        }
    }
    Err(unfitted)
}
