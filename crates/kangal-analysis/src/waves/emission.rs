// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an antenna, or a device that is none, sends at a distance over the
//! frequency, for a signal that is known.

use super::antenna::Laid;
use super::wave_error;
use crate::AnalysisError;
use kangal_waves::far::pattern;
use kangal_waves::{wave_number, Waves, Z0};
use std::f64::consts::PI;

/// Steps from pole to pole on which the largest field is looked for.
const ROWS: usize = 24;

/// What drives the first port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// W that come to it, the same at every frequency.
    Power(f64),
    /// A voltage behind the resistance of the port that goes up and down
    /// again and again, V: the lines that bound its parts, falling from
    /// `1/(π wide)` and again from `1/(π rise)` (C. R. Paul, Introduction to
    /// Electromagnetic Compatibility, 2nd ed., section 3.2).
    Pulses {
        height: f64,
        /// Hz.
        repeats: f64,
        /// s, at half the height, and from the bottom to the top.
        wide: f64,
        rise: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmissionAsked {
    /// So many frequencies over the range; each is solved.
    pub points: usize,
    /// mm.
    pub distance: f64,
    pub signal: Signal,
    /// The device stands over ground that throws all back: at worst both
    /// waves add up.
    pub ground: bool,
}

impl Signal {
    /// W that come to a port of `resistance` ohm at a frequency.
    pub fn power(&self, frequency: f64, resistance: f64) -> f64 {
        match *self {
            Signal::Power(p) => p,
            Signal::Pulses {
                height,
                repeats,
                wide,
                rise,
            } => {
                let falls = |t: f64| 1.0 / (PI * frequency * t).max(1.0);
                let volt = 2.0 * height * wide * repeats * falls(wide) * falls(rise);
                volt * volt / (8.0 * resistance)
            }
        }
    }

    fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        match *self {
            Signal::Power(p) => good(p),
            Signal::Pulses {
                height,
                repeats,
                wide,
                rise,
            } => good(height) && good(repeats) && good(wide) && good(rise) && wide * repeats < 1.0,
        }
    }
}

/// The field over the frequency (Hz): V/m, effective, the largest in any
/// direction at the distance.
pub(super) fn emission(
    waves: &mut Waves,
    laid: &Laid,
    [from, to]: [f64; 2],
    asked: &EmissionAsked,
    stopped: fn() -> bool,
) -> Result<Vec<[f64; 2]>, AnalysisError> {
    if !(asked.signal.is_usable() && asked.distance > 0.0 && asked.points > 0) {
        return Err(AnalysisError::BadInput("the signal or the distance"));
    }
    let steps = asked.points.max(2) - 1;
    let mut out = Vec::new();
    for i in 0..asked.points {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let frequency = from + (to - from) * i as f64 / steps as f64;
        let k = wave_number(frequency);
        let answer = waves.at(k).map_err(wave_error)?;
        let refer = answer.scattering.refer.first().map_or(0.0, |y| y.re);
        let line = answer.modes.first().and_then(|m| m.as_ref());
        let has_voltage = line.is_some_and(|m| m.is_line);
        if !has_voltage && matches!(asked.signal, Signal::Pulses { .. }) {
            let why = "a signal in volts needs a gap port, or a port of a line of two conductors";
            return Err(AnalysisError::Condition(why.into()));
        }
        // Below its cut-off nothing comes in.
        if !answer.scattering.there.first().is_some_and(|t| *t) {
            continue;
        }
        let power = asked.signal.power(frequency, 1.0 / refer);
        let far = laid.far(waves, &answer.driven(0, power), k)?;
        let strongest = pattern(&far, ROWS).strongest;
        // V/mm to V/m.
        let field = 1e3 * (Z0 * strongest).sqrt() / asked.distance;
        out.push([frequency, if asked.ground { 2.0 * field } else { field }]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulses_fall_from_two_corners() {
        // A clock of 100 MHz, 1 V, half on, 0.5 ns to rise.
        let signal = Signal::Pulses {
            height: 1.0,
            repeats: 1e8,
            wide: 5e-9,
            rise: 0.5e-9,
        };
        let volt = |f: f64| (8.0 * 50.0 * signal.power(f, 50.0)).sqrt();
        // The first part of a square: 2/π.
        assert!((volt(1e8) - 2.0 / PI).abs() < 1e-12);
        // 20, then 40 dB for ten times the frequency.
        assert!((volt(5e8) / volt(1e8) - 0.2).abs() < 1e-12);
        assert!((volt(1e10) / volt(1e11) - 100.0).abs() < 1e-9);
        assert!((volt(1e6) - 1.0).abs() < 1e-12);
        assert!(!Signal::Power(0.0).is_usable());
    }
}
