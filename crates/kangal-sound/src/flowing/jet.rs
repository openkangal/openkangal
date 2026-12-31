// SPDX-License-Identifier: AGPL-3.0-or-later
//! The noise of a round jet that blows into still air, slower than sound:
//! M. J. Lighthill's law of the eighth power (Proc. R. Soc. London A 222
//! (1954) 1). Design: `docs/design/flow-noise.md`, "Free jets".

use super::{octave, positive, power_level, Noise, OCTAVES};
use crate::SoundError;

/// Of air, J/(kg K), and its pressure, Pa.
const GAS: f64 = 287.05;
const PRESSURE: f64 = 101_325.0;
const HEATS: f64 = 1.4;
/// This part of the power of the jet, times the fifth power of its speed over
/// that of sound, is noise. An order of magnitude.
const PART: f64 = 1e-4;
/// Most noise is at `f D / U` of this.
const STROUHAL: f64 = 0.2;
const UNCERTAINTY: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jet {
    /// Of the nozzle, m.
    pub diameter: f64,
    /// m/s.
    pub velocity: f64,
    /// Of the jet and of the still air, K.
    pub temperature: f64,
    pub around: f64,
}

impl Jet {
    fn sound_around(&self) -> f64 {
        (HEATS * GAS * self.around).sqrt()
    }

    /// W.
    pub fn sound_power(&self) -> f64 {
        let density = PRESSURE / (GAS * self.temperature);
        let area = 0.25 * std::f64::consts::PI * self.diameter * self.diameter;
        let own = 0.5 * density * area * self.velocity.powi(3);
        PART * (self.velocity / self.sound_around()).powi(5) * own
    }

    /// Hz: where a band a third of an octave wide has most.
    pub fn loudest(&self) -> f64 {
        STROUHAL * self.velocity / self.diameter
    }

    /// The part of the power below `f`: per Hz it rises with the square of the
    /// frequency and falls with it again, as `x² / (x + b)⁴`.
    fn below(&self, f: f64) -> f64 {
        let x = 3.0 * f / self.loudest();
        (x / (1.0 + x)).powi(3)
    }

    pub fn noise(&self) -> Result<Noise, SoundError> {
        positive(&[
            ("the diameter of the jet", self.diameter),
            ("the velocity of the jet", self.velocity),
            ("the temperature of the jet", self.temperature),
            ("the temperature of the air around", self.around),
        ])?;
        let own = (HEATS * GAS * self.temperature).sqrt();
        let mach = self.velocity / self.sound_around();
        if self.velocity > own {
            return Err(SoundError::BadValue(format!(
                "a jet faster than the {own:.0} m/s of the sound in it (it hisses and screeches \
                 by other laws)"
            )));
        }
        let mut doubts = Vec::new();
        if mach < 0.3 {
            doubts.push(
                "in so slow a jet the noise that was made before the nozzle is mostly louder"
                    .into(),
            );
        }
        if mach > 1.0 {
            doubts.push("faster than the sound around, a jet is louder than the rule".into());
        }
        if self.temperature > 1.5 * self.around {
            doubts.push("in a hot jet the warmth makes noise of its own at low speeds".into());
        }
        let whole = self.sound_power();
        let part = |m: f64| {
            let band = octave(m);
            power_level(whole * (self.below(band.high) - self.below(band.low)))
        };
        Ok(Noise {
            bands: OCTAVES.map(part),
            tones: Vec::new(),
            uncertainty: UNCERTAINTY,
            doubts,
        })
    }
}
