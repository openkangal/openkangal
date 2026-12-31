// SPDX-License-Identifier: AGPL-3.0-or-later
//! The influence of the mean stress: the amplitude of the fully reversed
//! cycle that does the same damage (docs/design/fatigue.md, "Mean stress").

use crate::curve::SnCurve;
use crate::error::{positive, FatigueError};
use kangal_matdata::{Material, Property};

/// How the mean stress of a cycle counts. A mean in compression is given no
/// credit by the first four.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum MeanStress {
    /// Not at all.
    None,
    /// A straight line to the tensile strength; safe for most metals.
    #[default]
    Goodman,
    /// A straight line to the yield strength; safer still, no yielding.
    Soderberg,
    /// A parabola to the tensile strength; the middle of tests on ductile
    /// metals.
    Gerber,
    /// By the largest stress: `sqrt(max * amplitude)`; no material value
    /// needed. A cycle without tension does no damage.
    SmithWatsonTopper,
    /// `max^(1-g) amplitude^g` with the material's `g`, 0 to 1; 0.5 is
    /// [`MeanStress::SmithWatsonTopper`].
    Walker(f64),
    /// By the mean stress sensitivity `M`, 0 to 1, in four fields of the load
    /// ratio: `1 - M` in compression, slope `M` up to a load ratio of 0, a
    /// third of it up to 0.5 and level beyond.
    Sensitivity(f64),
    /// By more S-N curves at other stress ratios, read between them. Together
    /// with the main curve at least two different ratios.
    Curves(Vec<SnCurve>),
}

/// The strengths of the material, MPa.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Limits {
    pub tensile: Option<f64>,
    pub yielding: Option<f64>,
}

impl MeanStress {
    /// The best correction the material has data for at `t` kelvin: more S-N
    /// curves, else its mean stress sensitivity, else Goodman's line.
    pub fn of(material: &Material, t: f64) -> Result<MeanStress, FatigueError> {
        let more = SnCurve::others_of(material, t)?;
        if !more.is_empty() {
            return Ok(MeanStress::Curves(more));
        }
        match material.has(Property::MeanSensitivity) {
            true => Ok(MeanStress::Sensitivity(material.mean_sensitivity_at(t)?)),
            false => Ok(MeanStress::Goodman),
        }
    }

    pub(crate) fn check(&self, limits: Limits) -> Result<(), FatigueError> {
        match self {
            MeanStress::Goodman | MeanStress::Gerber => positive(
                (limits.tensile).ok_or(FatigueError::Missing("the tensile strength"))?,
                "the tensile strength",
            )
            .map(drop),
            MeanStress::Soderberg => positive(
                (limits.yielding).ok_or(FatigueError::Missing("the yield strength"))?,
                "the yield strength",
            )
            .map(drop),
            MeanStress::Walker(g) if !(*g > 0.0 && *g <= 1.0) => {
                Err(FatigueError::BadInput("Walker's exponent above 0 up to 1"))
            }
            MeanStress::Sensitivity(m) if !(0.0..1.0).contains(m) => Err(FatigueError::BadInput(
                "a mean stress sensitivity from 0 to below 1",
            )),
            MeanStress::Curves(curves) => curves.iter().try_for_each(|c| {
                c.check()?;
                (c.stress_ratio.is_some())
                    .then_some(())
                    .ok_or(FatigueError::BadInput(
                        "a stress ratio for every S-N curve of the mean stress",
                    ))
            }),
            _ => Ok(()),
        }
    }

    /// The amplitude of the fully reversed cycle that does the damage of
    /// `amplitude` about `mean`; infinite when the mean alone breaks the
    /// part. Not for [`MeanStress::Curves`], which have no such formula: the
    /// amplitude itself.
    pub(crate) fn reversed(&self, amplitude: f64, mean: f64, limits: Limits) -> f64 {
        let line = |limit: Option<f64>, power: i32| {
            let used = mean.max(0.0) / limit.unwrap_or(f64::INFINITY);
            let left = 1.0 - used.powi(power);
            if left > 0.0 {
                amplitude / left
            } else {
                f64::INFINITY
            }
        };
        match *self {
            MeanStress::None | MeanStress::Curves(_) => amplitude,
            MeanStress::Goodman => line(limits.tensile, 1),
            MeanStress::Soderberg => line(limits.yielding, 1),
            MeanStress::Gerber => line(limits.tensile, 2),
            MeanStress::SmithWatsonTopper => walker(amplitude, mean, 0.5),
            MeanStress::Walker(g) => walker(amplitude, mean, g),
            MeanStress::Sensitivity(m) => by_sensitivity(amplitude, mean, m),
        }
    }
}

fn walker(amplitude: f64, mean: f64, g: f64) -> f64 {
    let max = mean + amplitude;
    if max <= 0.0 {
        return 0.0;
    }
    max.powf(1.0 - g) * amplitude.powf(g)
}

fn by_sensitivity(amplitude: f64, mean: f64, m: f64) -> f64 {
    let flat = m / 3.0;
    if mean <= -amplitude {
        amplitude * (1.0 - m)
    } else if mean <= amplitude {
        amplitude + m * mean
    } else {
        (amplitude + flat * mean.min(3.0 * amplitude)) * (1.0 + m) / (1.0 + flat)
    }
}
