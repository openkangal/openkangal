// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a free fibre turns about the axis on its way.

use crate::error::WoundError;
use std::f64::consts::{FRAC_PI_2, PI};

/// What a body ends with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Flat,
    /// Half an ellipse turned about the axis, so high, mm.
    Dome(f64),
}

/// Along a cylinder, from one end to the other.
pub fn on_cylinder(radius: f64, length: f64, angle: f64) -> f64 {
    length * angle.tan() / radius
}

/// The friction, side force over the force into the surface, that lets the angle of a fibre
/// go from the first to the second of `angles` along a cylinder.
pub fn grip(radius: f64, length: f64, angles: [f64; 2]) -> f64 {
    let [one, two] = angles.map(|a| 1.0 / a.sin());
    radius * (one - two).abs() / length
}

/// Steps over the way to the least radius.
const STEPS: usize = 20_000;

impl End {
    /// From the edge of the cylinder in to `least`, the smallest radius of the
    /// fibre, and out again.
    pub fn turn(&self, radius: f64, least: f64) -> Result<f64, WoundError> {
        if !(least > 0.0 && least < radius) {
            return Err(WoundError::bad(
                "the fibre has to turn inside the body and outside its axis",
            ));
        }
        match self {
            // A straight line, seen from the middle.
            End::Flat => Ok(2.0 * (least / radius).acos()),
            End::Dome(high) if *high > 0.0 && high.is_finite() => {
                Ok(2.0 * dome(radius, *high, least))
            }
            End::Dome(_) => Err(WoundError::bad("the dome needs a height above 0")),
        }
    }
}

/// `r = R cos u`, `z = h sin u`. With `cos a = sqrt(1 - c²/r²)` the turn is the
/// integral of `c / (r sqrt(r² - c²))` along the meridian, whose end is taken away by
/// `r² = c² + (R² - c²) cos² v`.
fn dome(radius: f64, high: f64, least: f64) -> f64 {
    let (big, small) = (radius * radius, least * least);
    let at = |v: f64| {
        let r2 = small + (big - small) * v.cos().powi(2);
        // sin² u = (R² - r²) / R², and dr = -(R² - c²) sin v cos v / r dv.
        let sin_u2 = (big - small) * v.sin().powi(2) / big;
        let cos_u2 = r2 / big;
        // The meridian over dr: sqrt(R² sin² u + h² cos² u) / (R sin u).
        let along = (big * sin_u2 + high * high * cos_u2).sqrt();
        // c / (r sqrt(r² - c²)) * along / (R sin u) * (R² - c²) sin v cos v / r.
        least * along / r2
    };
    // sqrt(r² - c²) = sqrt(R² - c²) cos v and R sin u = sqrt(R² - c²) sin v went out.
    let step = FRAC_PI_2 / STEPS as f64;
    let sum: f64 = (0..STEPS).map(|k| at((k as f64 + 0.5) * step)).sum();
    sum * step
}

/// To one turn, from -half to half of one.
pub(crate) fn nearest(turn: f64) -> f64 {
    (turn + PI).rem_euclid(2.0 * PI) - PI
}
