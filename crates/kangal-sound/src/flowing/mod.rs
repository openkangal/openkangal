// SPDX-License-Identifier: AGPL-3.0-or-later
//! The noise of fans, free jets and pipes with flow, estimated by published
//! rules of thumb: no flow is computed. Each says how far it may be off and
//! where it does not hold. In m, s, kg, Pa and K. Design:
//! `docs/design/flow-noise.md`.

mod fan;
mod jet;
mod pipe;

pub use fan::{Fan, FanKind};
pub use jet::Jet;
pub use pipe::Pipe;

use crate::heard::Tone;
use crate::levels::{a_weighting, of_power, together, Band, IN_AIR, POWER};
use crate::SoundError;
use std::f64::consts::{PI, SQRT_2};

/// The middles of the bands, an octave each, Hz.
pub const OCTAVES: [f64; 8] = [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// The band an octave wide around `middle`.
pub fn octave(middle: f64) -> Band {
    Band {
        low: middle / SQRT_2,
        middle,
        high: middle * SQRT_2,
    }
}

/// A noise as sound power.
#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    /// In each of [`OCTAVES`], dB, without the tones.
    pub bands: [f64; 8],
    /// Single tones: Hz and dB.
    pub tones: Vec<(f64, f64)>,
    /// So many dB more or less can come out.
    pub uncertainty: f64,
    /// Where the rule is stretched, in words.
    pub doubts: Vec<String>,
}

/// Where the noise is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard {
    /// So many m away with nothing around; `half`: on a hard floor, which
    /// throws it all to one side.
    Outside { distance: f64, half: bool },
    /// In a pipe of this section, m², as plane waves.
    InPipe { section: f64 },
}

impl Heard {
    /// The level of the pressure over that of the power, dB, in air
    /// (`rho c` = 413 kg/(m² s) at 20 °C and 101 325 Pa).
    pub fn less(self) -> f64 {
        let area = match self {
            Heard::Outside { distance, half } => {
                let whole = 4.0 * PI * distance * distance;
                if half {
                    0.5 * whole
                } else {
                    whole
                }
            }
            Heard::InPipe { section } => section,
        };
        10.0 * (POWER * 413.0 / (area * IN_AIR * IN_AIR)).log10()
    }
}

impl Noise {
    /// The level of all of it.
    pub fn level(&self) -> f64 {
        let tones = self.tones.iter().map(|t| t.1);
        together(self.bands.into_iter().chain(tones))
    }

    /// As the ear hears it, dB(A).
    pub fn level_a(&self) -> f64 {
        let bands = OCTAVES.iter().zip(self.bands).map(|(f, l)| (*f, l));
        let all = bands.chain(self.tones.iter().copied());
        together(all.map(|(f, l)| l + a_weighting(f)))
    }

    /// The pressure, to be listened to: bands with their mean squares, Pa²,
    /// and tones.
    pub fn at(&self, place: Heard) -> (Vec<(Band, f64)>, Vec<Tone>) {
        let less = place.less();
        let square = |l: f64| IN_AIR * IN_AIR * 10f64.powf(0.1 * (l + less));
        let bands = OCTAVES.iter().zip(self.bands);
        let tone = |&(frequency, l): &(f64, f64)| Tone {
            frequency,
            peak: (2.0 * square(l)).sqrt(),
        };
        (
            bands.map(|(f, l)| (octave(*f), square(l))).collect(),
            self.tones.iter().map(tone).collect(),
        )
    }
}

/// Refuses what is not above zero.
fn positive(all: &[(&str, f64)]) -> Result<(), SoundError> {
    match all.iter().find(|(_, v)| !(*v > 0.0 && v.is_finite())) {
        Some((name, _)) => Err(SoundError::BadValue((*name).into())),
        None => Ok(()),
    }
}

/// In dB, a power in W.
fn power_level(watts: f64) -> f64 {
    of_power(watts.max(1e-6 * POWER), POWER)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
