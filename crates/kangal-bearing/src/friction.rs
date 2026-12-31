// SPDX-License-Identifier: AGPL-3.0-or-later
//! The friction of a rolling bearing and the heat it makes, by the formulas
//! of Palmgren with the factors makers give for the usual series
//! (docs/design/bearings.md, "Friction").

use crate::error::not_negative;
use crate::{per_minute, BearingError, Kind, Rolling, State};

/// How the bearing gets its oil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Oil {
    /// Oil mist, oil and air, or run-in grease.
    Little,
    /// An oil bath up to the middle of the lowest ball, or oil that runs
    /// through.
    Bath,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Friction {
    /// The moment of the oil and that of the load, N·mm.
    pub of_oil: f64,
    pub of_load: f64,
    /// W.
    pub heat: f64,
}

impl Friction {
    /// The whole moment, N·mm.
    pub fn moment(&self) -> f64 {
        self.of_oil + self.of_load
    }
}

/// Below this product of viscosity and speed the oil resists the same at all
/// speeds.
const SLOW: f64 = 2000.0;

impl Rolling {
    /// Under the radial force `radial` at `state`, with oil of `viscosity`
    /// mm²/s.
    pub fn friction(
        &self,
        state: &State,
        radial: f64,
        viscosity: f64,
        oil: Oil,
    ) -> Result<Friction, BearingError> {
        not_negative(viscosity, "the viscosity of the oil")?;
        not_negative(radial, "the radial force")?;
        let speed = per_minute(state.speed);
        let factor = match oil {
            Oil::Little => 1.3,
            Oil::Bath => 2.0,
        };
        let flows = (viscosity * speed).max(SLOW);
        let of_oil = 1e-7 * factor * flows.powf(2.0 / 3.0) * self.circle.powi(3);
        // The force at rest that would press the most loaded ball as much.
        let like = state.most_loaded()[0] * self.count as f64 * self.angle().cos() / 5.0;
        let strain = like / self.at_rest();
        let along = state.axial;
        let (share, felt) = match self.kind {
            Kind::Balls { angle, .. } if angle > 0.0 => {
                (0.001 * strain.powf(0.33), along - 0.1 * radial)
            }
            Kind::Balls { .. } => (0.0009 * strain.sqrt(), 3.3 * along - 0.1 * radial),
            Kind::Rollers { .. } => (0.0003, radial),
            // Without what the rib rubs: to be checked.
            Kind::Cones { .. } => (0.0004, 0.8 * along / self.angle().tan()),
        };
        let of_load = share * felt.max(radial) * self.circle;
        Ok(Friction {
            of_oil: if speed > 0.0 { of_oil } else { 0.0 },
            of_load,
            heat: 1e-3 * (of_oil + of_load) * state.speed,
        })
    }
}
