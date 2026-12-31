// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::part::{Domain, Now, Part};
use crate::BlockError;

const GRAVITY: f64 = 9.806_65;

/// What air and a slope do to a vehicle. Its rolling is Dry Friction to a
/// frame, so that it can stand.
pub struct Road {
    of: [Domain; 1],
    /// kg, for the slope.
    mass: f64,
    /// N s²/m².
    by_square: f64,
}

impl Road {
    /// `area` is the drag area in m², `air` its density in kg/m³.
    pub fn new(mass: f64, area: f64, air: f64) -> Result<Road, BlockError> {
        let by_square = 0.5 * area * air;
        match mass >= 0.0 && by_square >= 0.0 && (mass + by_square).is_finite() {
            true => Ok(Road {
                of: [Domain::Sliding],
                mass,
                by_square,
            }),
            false => BlockError::drawn("mass, drag area and air are not below 0"),
        }
    }
}

impl Part for Road {
    /// The slope, \u{b0}, and the wind from ahead, m/s.
    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        1
    }

    fn joints(&self) -> &[Domain] {
        &self.of
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let over = now.speeds[0] + now.inputs[1];
        let slope = now.inputs[0].to_radians().sin();
        out[0] = self.by_square * over * over.abs() + self.mass * GRAVITY * slope;
    }

    fn through(&self, now: &Now, out: &mut [f64]) {
        self.give(now, out);
        out[0] = -out[0];
    }
}
