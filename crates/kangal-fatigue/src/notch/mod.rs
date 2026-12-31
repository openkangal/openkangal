// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sharp notches: a crack does not start by the peak at the skin but by the
//! stress a little below it (docs/design/fatigue.md, "Notches"; D. Taylor,
//! International Journal of Fatigue 21, 1999; L. Susmel and D. Taylor, ECF 15).
//!
//! How far below is a length of the material, [`Length`]: with it a long crack
//! at its threshold and a smooth bar at its limit both come out right.
//! [`Support`] reads the stresses of a mesh there.

mod cloud;
mod support;

#[cfg(test)]
mod tests;

pub use support::{Body, Support};

use crate::curve::Below;
use crate::error::FatigueError;
use crate::factors::Factors;
use crate::judge::Judge;
use crate::safety::largest_factor;
use crate::strength::{Strength, StressLife};
use kangal_matdata::Material;
use std::f64::consts::PI;

/// Which stress below the skin counts, each part of the tensor by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The mean over twice the length.
    Line,
    /// The stress at half of the length.
    Point,
}

/// Where a length comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Typed,
    /// The threshold of a long crack and the limit of a smooth bar.
    Threshold,
    /// Tests of notched steel bars, by the tensile strength.
    Strength,
    /// The same, for a strength outside those tests: that of the nearest one.
    OutsideTests,
}

/// The length of a material at which it feels a notch, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub mm: f64,
    pub from: Source,
}

/// `(1 / pi) (threshold / limit)²`: both as ranges at one load ratio,
/// MPa·√mm and MPa.
pub fn critical_length(threshold: f64, limit: f64) -> f64 {
    (threshold / limit).powi(2) / PI
}

/// Tensile strength, MPa, and Neuber's length of steels, mm, by P. Kuhn and
/// H. F. Hardrath, NACA TN 2805, 1952.
const STEELS: [[f64; 2]; 10] = [
    [413.0, 0.305],
    [427.0, 0.264],
    [535.0, 0.175],
    [604.0, 0.137],
    [722.0, 0.091],
    [798.0, 0.071],
    [865.0, 0.058],
    [925.0, 0.046],
    [978.0, 0.038],
    [1129.0, 0.021],
];

/// The length here over Neuber's: both say the same of a deep notch that is as
/// sharp as a crack, `2 sqrt(t / A) = 1.1215 sqrt(t / L)`.
const OF_NEUBER: f64 = 0.5 * 1.1215 * 0.5 * 1.1215;

/// By the tensile strength of a steel, straight between the tests over the
/// root of the length.
fn of_steel(tensile: f64) -> Length {
    let root = |i: usize| STEELS[i][1].sqrt();
    let last = STEELS.len() - 1;
    let above = STEELS.partition_point(|s| s[0] < tensile);
    let (root, from) = match above {
        0 if tensile < STEELS[0][0] => (root(0), Source::OutsideTests),
        0 => (root(0), Source::Strength),
        n if n > last => (root(last), Source::OutsideTests),
        n => {
            let [low, high] = [STEELS[n - 1][0], STEELS[n][0]];
            let part = (tensile - low) / (high - low);
            let root = root(n - 1) + part * (root(n) - root(n - 1));
            (root, Source::Strength)
        }
    };
    Length {
        mm: OF_NEUBER * root * root,
        from,
    }
}

impl Length {
    /// That of `material` at `t` kelvin, whose life goes by `strength`: from
    /// its threshold and its curve, for a steel else from its tensile strength.
    pub fn of(material: &Material, strength: &StressLife, t: f64) -> Result<Length, FatigueError> {
        let growth = material.crack_growth_at(t).ok();
        let threshold = growth.map(|g| g.threshold).filter(|v| *v > 0.0);
        if let Some(threshold) = threshold {
            return Ok(Length {
                mm: critical_length(threshold, strength.limit_range()?),
                from: Source::Threshold,
            });
        }
        match strength.tensile.filter(|_| material.is_steel()) {
            Some(tensile) => Ok(of_steel(tensile)),
            None => Err(FatigueError::Together(
                "how far below the skin a notch is felt is not known: give the material a threshold of crack growth, or type the length",
            )),
        }
    }
}

impl StressLife {
    /// MPa, from nothing to this and back: what a smooth bar stands as often
    /// as the last point of its curve says.
    pub fn limit_range(&self) -> Result<f64, FatigueError> {
        let smooth = StressLife {
            factors: Factors::default(),
            below: Below::SameSlope,
            ..self.clone()
        };
        let judge = Judge::new(&Strength::Stress(smooth), None)?;
        // Checked by then to have points.
        let cycles = self.curve.points[self.curve.points.len() - 1][0];
        Ok(2.0 * largest_factor(1.0 / cycles, |a| 1.0 / judge.cycles(a, a)))
    }
}
