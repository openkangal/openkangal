// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Modify tools need to know about a spline: parameters along it
//! (from 0 at its start) and the pieces cut out of it
//! (docs/design/spline.md, "Trim").

use crate::curve_offset::FreeCurve;
use glam::DVec2;
use kangal_kernel::profile::Curve2;

/// The parameter of the point of the spline nearest `p`, from its start.
pub(super) fn param(curve: &Curve2, p: DVec2) -> f64 {
    FreeCurve::of(curve).map_or(0.0, |f| f.project(p) - f.domain()[0])
}

/// The length of the parameter range.
pub(super) fn span(curve: &Curve2) -> f64 {
    FreeCurve::of(curve).map_or(0.0, |f| f.domain()[1] - f.domain()[0])
}

/// The point at parameter `u`.
pub(super) fn point_at(curve: &Curve2, u: f64) -> DVec2 {
    FreeCurve::of(curve).map_or(DVec2::ZERO, |f| f.point(f.domain()[0] + u))
}

/// The piece from `u0` to `u1`; the whole curve when it cannot be fitted.
pub(super) fn piece(curve: &Curve2, u0: f64, u1: f64) -> Curve2 {
    FreeCurve::of(curve)
        .and_then(|f| {
            let a = f.domain()[0];
            f.part(a + u0, a + u1).ok()
        })
        .unwrap_or_else(|| curve.clone())
}

/// The pieces of an open spline cut at the sorted parameters `us`.
pub(super) fn pieces(curve: &Curve2, us: &[f64]) -> Vec<Curve2> {
    if us.is_empty() {
        return vec![curve.clone()];
    }
    let mut at = vec![0.0];
    at.extend(us);
    at.push(span(curve));
    at.windows(2).map(|w| piece(curve, w[0], w[1])).collect()
}
