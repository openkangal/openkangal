// SPDX-License-Identifier: AGPL-3.0-or-later
//! The width of the beam that gives a lens a certain f-number.

use super::beam::{Beam, Sight};
use super::System;
use crate::error::OpticsError;

const ROUNDS: usize = 40;
/// How well the f-number is met, as a part of it.
const NEAR: f64 = 1e-6;

/// The diameter of the entrance pupil for the f-number `wanted`. For light
/// from far away it is the focal length over the diameter. For an object at
/// `distance` it is the working one, 1/(2·n·sin) of the light at the picture,
/// by the real ray at the rim.
pub fn width_for(system: &System, distance: f64, nm: f64, wanted: f64) -> Result<f64, OpticsError> {
    const WHAT: OpticsError = OpticsError::Value("the f-number");
    if !(wanted.is_finite() && wanted > 0.0) {
        return Err(WHAT);
    }
    let of = |width: f64| Beam { width, distance };
    let first = system.first_order(&of(1.0), &system.colour(nm)?)?;
    let far = first.focal.abs() / wanted;
    if distance.is_infinite() {
        return Ok(far);
    }
    let working = |width: f64| -> Result<f64, OpticsError> {
        let sight = Sight::new(system, of(width), &[nm])?;
        let colour = &sight.colours[0];
        let count = system.surfaces.len();
        let ray = sight.ray(0.0, [0.0, 1.0], colour).ok_or(WHAT)?;
        let path = system.follow(&ray, colour, count, false);
        let along = path.map_err(|_| WHAT)?.along;
        let sine = colour.indices[count] * along.x.hypot(along.y);
        Ok(0.5 / sine)
    };
    // The sine grows nearly evenly with the width: steps of a secant for it.
    let sine = 0.5 / wanted;
    let mut width = far;
    let mut before: Option<[f64; 2]> = None;
    for _ in 0..ROUNDS {
        let own = match working(width) {
            Ok(n) => 0.5 / n,
            // Too wide for the faces.
            Err(_) => {
                width *= 0.5;
                before = None;
                continue;
            }
        };
        if (own / sine - 1.0).abs() < NEAR {
            return Ok(width);
        }
        let slope = match before {
            Some([w, s]) if w != width && s != own => (own - s) / (width - w),
            _ => own / width,
        };
        before = Some([width, own]);
        let next = width + (sine - own) / slope;
        width = next.clamp(0.2 * width, 5.0 * width);
    }
    Err(WHAT)
}
