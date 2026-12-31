// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an endless flat panel keeps back of the sound that meets it, by
//! formulas. Real panels, held at their rims, differ below their first few
//! resonances. Any consistent units. Design: `docs/design/sound.md`,
//! "Through a panel".

use crate::{Medium, SoundError};
use kangal_linsolve::c64;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    /// Mass of an area.
    pub mass: f64,
    /// Against bending, of a width of one; 0: limp.
    pub bending: f64,
    /// The part of the energy of bending lost over a turn, divided by 2 pi.
    pub loss: f64,
}

/// Where the sound comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comes {
    /// Under this angle from the normal, below a right angle.
    Under(f64),
    /// From all sides alike, up to this angle from the normal.
    FromAll(f64),
}

/// Cells of the sum over the angles, in the part where the panel is met almost
/// along itself, and elsewhere.
const GRAZING: usize = 400;
const REST: usize = 20_000;
/// Between the two, as the square of the cosine.
const BORDER: f64 = 0.01;
/// Below this no sound is left, whatever the panel.
const LEAST: f64 = 1e-16;

impl Panel {
    /// A plate of one material.
    pub fn plate(thickness: f64, density: f64, young: f64, poisson: f64, loss: f64) -> Panel {
        Panel {
            mass: density * thickness,
            bending: young * thickness.powi(3) / (12.0 * (1.0 - poisson * poisson)),
            loss,
        }
    }

    fn check(&self) -> Result<(), SoundError> {
        let good = self.mass > 0.0
            && self.mass.is_finite()
            && self.bending >= 0.0
            && self.bending.is_finite()
            && (0.0..1.0).contains(&self.loss);
        match good {
            true => Ok(()),
            false => Err(SoundError::BadValue("a panel".into())),
        }
    }

    /// From here on waves in the panel run as fast as some sound along it, and
    /// it lets that through. `None`: a limp panel has none.
    pub fn critical(&self, medium: &Medium) -> Option<f64> {
        (self.bending > 0.0)
            .then(|| medium.speed * medium.speed / TAU * (self.mass / self.bending).sqrt())
    }

    /// Pressure over velocity, for the square of the sine of the angle.
    fn impedance(&self, medium: &Medium, frequency: f64, sine2: f64) -> c64 {
        let over = self.critical(medium).map_or(0.0, |c| frequency / c);
        let bends = c64::new(1.0, self.loss) * (over * sine2).powi(2);
        c64::new(0.0, TAU * frequency * self.mass) * (c64::new(1.0, 0.0) - bends)
    }

    /// The part of the energy that gets through under one angle.
    fn through(&self, medium: &Medium, frequency: f64, cosine2: f64) -> f64 {
        let own = self.impedance(medium, frequency, 1.0 - cosine2);
        let by = cosine2.max(0.0).sqrt() / (2.0 * medium.impedance());
        1.0 / (c64::new(1.0, 0.0) + own * by).norm_sqr()
    }

    /// Of a wave that comes so, the part of the energy that gets through.
    pub fn passes(&self, medium: &Medium, frequency: f64, comes: Comes) -> Result<f64, SoundError> {
        self.check()?;
        medium.check()?;
        let right = 0.25 * TAU;
        let bad = |what: &str| Err(SoundError::BadValue(what.into()));
        if !(frequency > 0.0 && frequency.is_finite()) {
            return bad("a frequency");
        }
        match comes {
            Comes::Under(a) if (0.0..right).contains(&a) => {
                Ok(self.through(medium, frequency, a.cos().powi(2)))
            }
            Comes::FromAll(a) if a > 0.0 && a <= right * (1.0 + 1e-12) => {
                Ok(self.mean(medium, frequency, a.cos().max(0.0).powi(2)))
            }
            _ => bad("the angle the sound comes under"),
        }
    }

    /// The mean over the squares of the cosine from `least` to 1, which count
    /// alike in a sound from all sides.
    fn mean(&self, medium: &Medium, frequency: f64, least: f64) -> f64 {
        let at = |c: f64| self.through(medium, frequency, c);
        let mut sum = 0.0;
        let low = least.max(LEAST);
        // Below that the panel is met along itself: all gets through.
        sum += low - least;
        if low < BORDER {
            // Cells that grow by the same factor.
            let by = (BORDER / low).powf(1.0 / GRAZING as f64);
            let mut from = low;
            for _ in 0..GRAZING {
                let to = from * by;
                sum += (to - from) / 6.0 * (at(from) + 4.0 * at(0.5 * (from + to)) + at(to));
                from = to;
            }
        }
        let from = low.max(BORDER);
        let cell = (1.0 - from) / REST as f64;
        let rest: f64 = (0..REST).map(|i| at(from + cell * (i as f64 + 0.5))).sum();
        (sum + rest * cell) / (1.0 - least)
    }
}

/// Two panels with a space of `gap` between them that holds the same medium,
/// met at right angles: the part of the energy that gets through.
pub fn two_pass(
    panels: [&Panel; 2],
    gap: f64,
    medium: &Medium,
    frequency: f64,
) -> Result<f64, SoundError> {
    panels.iter().try_for_each(|p| p.check())?;
    medium.check()?;
    if !(gap > 0.0 && gap.is_finite() && frequency > 0.0 && frequency.is_finite()) {
        return Err(SoundError::BadValue(
            "the space between the panels or a frequency".into(),
        ));
    }
    let z = medium.impedance();
    let [first, second] = panels.map(|p| p.impedance(medium, frequency, 0.0));
    let (sin, cos) = (TAU * frequency / medium.speed * gap).sin_cos();
    let j = c64::new(0.0, 1.0);
    // Pressure and velocity before the first by those behind the gap.
    let (a, b) = (first * j * sin / z + cos, first * cos + j * z * sin);
    let (c, d) = (j * sin / z, c64::new(cos, 0.0));
    // And then behind the second.
    let sum = a + (a * second + b) / z + c * z + c * second + d;
    Ok(4.0 / sum.norm_sqr())
}

/// Where the two swing against each other on the air between them, and keep
/// back next to nothing.
pub fn against_each_other(panels: [&Panel; 2], gap: f64, medium: &Medium) -> f64 {
    let each: f64 = panels.iter().map(|p| 1.0 / p.mass).sum();
    (medium.density * medium.speed * medium.speed / gap * each).sqrt() / TAU
}

/// In dB, of a part of the energy that gets through.
pub fn loss(passes: f64) -> f64 {
    -10.0 * passes.log10()
}

/// The curve of ISO 717-1 in thirds of an octave from 100 to 3150 Hz.
pub const RATED: [f64; 16] = [
    33.0, 36.0, 39.0, 42.0, 45.0, 48.0, 51.0, 52.0, 53.0, 54.0, 55.0, 56.0, 56.0, 56.0, 56.0, 56.0,
];

/// The weighted reduction index of losses in the 16 bands of [`RATED`]: the
/// curve is moved in whole dB as high as the losses miss it by 32 dB in all
/// at most, and read at 500 Hz.
pub fn rated(losses: &[f64; 16]) -> f64 {
    let missed = |by: f64| -> f64 {
        let each = losses.iter().zip(RATED);
        each.map(|(l, r)| (r + by - l).max(0.0)).sum()
    };
    let mut by = -60.0;
    while by < 200.0 && missed(by + 1.0) <= 32.0 {
        by += 1.0;
    }
    RATED[7] + by
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod tests;
