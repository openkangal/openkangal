// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds: S-N curves by class and the structural stress at the toe of a weld
//! from the stresses beside it (docs/design/fatigue.md, "Welds").
//!
//! The structural stress holds what the shape of the joint does and leaves
//! out the notch of the weld itself, which the class covers. It is read
//! outside the notch and carried on to the toe. Take it across the weld, with
//! [`crate::Measure::Direction`]. The mean stress has no influence: a weld is
//! full of stress of its own.
//!
//! The root of a seam that is not welded through goes by the force in its
//! throat: [`Root`].

mod life;
mod root;
#[cfg(test)]
mod tests;
mod toe;
#[cfg(test)]
mod toe_tests;

pub use life::{Along, Judged};
pub use root::{Carried, Root};
pub use toe::{Plate, Toe};

use crate::curve::SnCurve;
use crate::error::{positive, FatigueError};
use crate::strength::StressLife;

/// The public rules the curve is made after.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rules {
    /// EN 1993-1-9: slope 3 to 5 million cycles, then 5, no damage below the
    /// stress of 100 million.
    #[default]
    Eurocode,
    /// The recommendations of the International Institute of Welding: slope
    /// 3 to 10 million cycles, then 22; for loads that vary 5 and a damage
    /// sum of 0.5.
    Institute,
}

/// What the class is given for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Acting {
    /// Stress across the weld or along it.
    #[default]
    Normal,
    /// Shear along the weld: slope 5 to 100 million cycles.
    Shear,
}

/// A weld by its class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weld {
    /// The stress range in MPa that is stood for two million cycles: 100 or
    /// 90 for the structural stress of most steel joints.
    pub class: f64,
    pub rules: Rules,
    pub acting: Acting,
    /// The loads vary: small cycles do damage below the limit for a constant
    /// range too.
    pub varying: bool,
    /// Divides the stresses of the curve; 1.0 to 1.35 are usual.
    pub safety: f64,
    /// The thickness in mm and the exponent (0.1 to 0.3) by which plates over
    /// 25 mm are weaker.
    pub thickness: Option<(f64, f64)>,
}

/// The cycles a class is given for.
const CLASS: f64 = 2e6;

/// Plates up to this thickness count in full, mm.
const FULL_THICKNESS: f64 = 25.0;

/// Where the curve starts: the rules hold from here on.
const START: f64 = 1e4;

impl Weld {
    /// A class with the usual rules, a constant range and no reserves.
    pub fn new(class: f64) -> Weld {
        Weld {
            class,
            rules: Rules::default(),
            acting: Acting::default(),
            varying: false,
            safety: 1.0,
            thickness: None,
        }
    }

    /// The curve of the class, for any stress ratio.
    pub fn curve(&self) -> Result<SnCurve, FatigueError> {
        let mut class = positive(self.class, "the class of the weld")?;
        class /= positive(self.safety, "the safety factor of the weld")?;
        if let Some((t, exponent)) = self.thickness {
            positive(t, "the thickness at the weld")?;
            if !(0.0..=1.0).contains(&exponent) {
                return Err(FatigueError::BadInput(
                    "an exponent of the thickness from 0 to 1",
                ));
            }
            class *= (FULL_THICKNESS / t).min(1.0).powf(exponent);
        }
        // Slopes and the cycles up to which they hold; the last one ends at a
        // limit, or goes on.
        let (pieces, limit): (&[(f64, f64)], bool) = match (self.acting, self.rules, self.varying) {
            (Acting::Normal, Rules::Eurocode, false) => (&[(3.0, 5e6)], true),
            (Acting::Normal, Rules::Eurocode, true) => (&[(3.0, 5e6), (5.0, 1e8)], true),
            (Acting::Normal, Rules::Institute, false) => (&[(3.0, 1e7), (22.0, 1e9)], false),
            (Acting::Normal, Rules::Institute, true) => (&[(3.0, 1e7), (5.0, 1e9)], false),
            (Acting::Shear, Rules::Eurocode, _) => (&[(5.0, 1e8)], true),
            (Acting::Shear, Rules::Institute, false) => (&[(5.0, 1e8), (22.0, 1e9)], false),
            (Acting::Shear, Rules::Institute, true) => (&[(5.0, 1e9)], false),
        };
        // Half of the range is the amplitude.
        let mut at = [START, 0.5 * class * (CLASS / START).powf(1.0 / pieces[0].0)];
        let mut points = vec![at];
        for &(slope, end) in pieces {
            at = [end, at[1] * (at[0] / end).powf(1.0 / slope)];
            points.push(at);
        }
        Ok(SnCurve::table(points, None, limit))
    }

    /// The curve with the damage sum of the rules.
    pub fn strength(&self) -> Result<StressLife, FatigueError> {
        let mut out = StressLife::new(self.curve()?, None, None);
        if self.varying && self.rules == Rules::Institute {
            out.damage_limit = 0.5;
        }
        Ok(out)
    }
}

/// How the structural stress is carried on to the toe of the weld, after the
/// recommendations of the International Institute of Welding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HotSpot {
    /// On a plate, from two places; elements up to 0.4 of the thickness.
    #[default]
    Linear,
    /// On a plate, from three places, where the stress bends much.
    Quadratic,
    /// On a plate with elements as large as the thickness.
    Coarse,
    /// On the edge of a plate, from places at fixed distances.
    Edge,
}

impl HotSpot {
    /// The distances from the toe at which the stress is read, mm.
    pub fn places(self, thickness: f64) -> Vec<f64> {
        let of_thickness = |parts: &[f64]| parts.iter().map(|p| p * thickness).collect();
        match self {
            HotSpot::Linear => of_thickness(&[0.4, 1.0]),
            HotSpot::Quadratic => of_thickness(&[0.4, 0.9, 1.4]),
            HotSpot::Coarse => of_thickness(&[0.5, 1.5]),
            HotSpot::Edge => vec![4.0, 8.0, 12.0],
        }
    }

    fn weights(self) -> &'static [f64] {
        match self {
            HotSpot::Linear => &[1.67, -0.67],
            HotSpot::Quadratic => &[2.52, -2.24, 0.72],
            HotSpot::Coarse => &[1.5, -0.5],
            HotSpot::Edge => &[3.0, -3.0, 1.0],
        }
    }

    /// The structural stress from the tensors at [`HotSpot::places`].
    pub fn stress(self, read: &[[f64; 6]]) -> Result<[f64; 6], FatigueError> {
        let weights = self.weights();
        if read.len() != weights.len() {
            return Err(FatigueError::BadInput(
                "one stress for each place beside the weld",
            ));
        }
        let mut out = [0.0; 6];
        for (stress, weight) in read.iter().zip(weights) {
            for (o, s) in out.iter_mut().zip(stress) {
                *o += weight * s;
            }
        }
        Ok(out)
    }
}
