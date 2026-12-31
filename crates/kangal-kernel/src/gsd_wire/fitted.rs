// SPDX-License-Identifier: AGPL-3.0-or-later
//! A curve given point by point, as a cubic B-spline that keeps the
//! directions at its ends (docs/design/surface-options.md §18).

use super::GsdWireError;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::Curve;
use crate::wireframe::{Piece, FIT_TOL};
use glam::DVec3;
use std::sync::Arc;

/// Intervals to start with, and the most.
const FIRST: usize = 32;
const MOST: usize = 1024;

/// The curve through `at(0..=1)`, refined until the places between are
/// within a tenth of [`FIT_TOL`]; `tangents` are its directions at the start
/// and the end where they are known.
pub fn fitted(
    at: &dyn Fn(f64) -> Option<DVec3>,
    tangents: [Option<DVec3>; 2],
) -> Result<Piece, GsdWireError> {
    let place = |x: f64| {
        at(x)
            .filter(|p| p.is_finite())
            .ok_or(GsdWireError::NoResult)
    };
    let mut n = FIRST;
    loop {
        let points = (0..=n)
            .map(|k| place(k as f64 / n as f64))
            .collect::<Result<Vec<_>, _>>()?;
        let options = Interpolation {
            start_tangent: tangents[0],
            end_tangent: tangents[1],
            ..Interpolation::default()
        };
        let made = BsplineCurve::interpolate(&points, &options)
            .map_err(|e| GsdWireError::Fit(e.to_string()))?;
        let range = made.domain();
        let curve = Curve::Bspline(Arc::new(made));
        let mut off: f64 = 0.0;
        for k in 0..n {
            off = off.max(curve.distance(place((k as f64 + 0.5) / n as f64)?));
        }
        if off <= 0.1 * FIT_TOL {
            return Ok((curve, range));
        }
        if n >= MOST {
            return Err(GsdWireError::Fit(format!(
                "deviation {off:.2e} mm after {n} points"
            )));
        }
        n *= 2;
    }
}
