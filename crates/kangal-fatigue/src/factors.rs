// SPDX-License-Identifier: AGPL-3.0-or-later
//! What lowers the endurance limit of a part against that of a polished
//! small specimen (docs/design/fatigue.md, "Factors").

use crate::error::{positive, FatigueError};

/// The finish of the surface.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Surface {
    /// Like the specimen of the curve.
    #[default]
    Polished,
    Ground,
    /// Machined or cold drawn.
    Machined,
    HotRolled,
    Forged,
    /// By the mean roughness depth Rz in µm, for rolled steel.
    Roughness(f64),
    /// A factor from elsewhere, 0 to 1 (above 1 for a treated surface).
    Given(f64),
}

/// The share of parts that reach the life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reliability {
    /// The middle of the tests.
    #[default]
    Half,
    Percent90,
    Percent95,
    Percent99,
    Percent999,
    Percent9999,
}

/// The factors on the endurance limit. They act in full from the last point
/// of the S-N curve on and fade to nothing at 1000 cycles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Factors {
    pub surface: Surface,
    /// The diameter, or the thickness that bends, in mm, for a stress that
    /// falls towards the inside; `None`: no influence of the size.
    pub size: Option<f64>,
    pub reliability: Reliability,
    /// Anything else: temperature, corrosion, a treatment.
    pub other: f64,
}

impl Default for Factors {
    fn default() -> Factors {
        Factors {
            surface: Surface::Polished,
            size: None,
            reliability: Reliability::Half,
            other: 1.0,
        }
    }
}

impl Factors {
    /// The product of all factors for a material of this tensile strength.
    pub fn total(&self, tensile: Option<f64>) -> Result<f64, FatigueError> {
        let other = positive(self.other, "the other factor")?;
        let size = self.size.map_or(Ok(1.0), size_factor)?;
        Ok(self.surface.factor(tensile)? * size * self.reliability.factor() * other)
    }
}

impl Surface {
    /// Never above 1, except a given one.
    pub fn factor(self, tensile: Option<f64>) -> Result<f64, FatigueError> {
        let strength = || {
            positive(
                tensile.ok_or(FatigueError::BadInput(
                    "the tensile strength, for the factor of the surface",
                ))?,
                "the tensile strength",
            )
        };
        let power = |a: f64, b: f64| Ok((a * strength()?.powf(b)).min(1.0));
        match self {
            Surface::Polished => Ok(1.0),
            Surface::Ground => power(1.58, -0.085),
            Surface::Machined => power(4.51, -0.265),
            Surface::HotRolled => power(57.7, -0.718),
            Surface::Forged => power(272.0, -0.995),
            Surface::Roughness(rz) => {
                let rz = positive(rz, "the roughness")?.max(1.0);
                let f = 1.0 - 0.22 * rz.log10() * (2.0 * strength()? / 400.0).log10();
                if f > 0.0 {
                    Ok(f.min(1.0))
                } else {
                    Err(FatigueError::BadInput("a roughness within the formula"))
                }
            }
            Surface::Given(f) => positive(f, "the factor of the surface"),
        }
    }
}

impl Reliability {
    pub const ALL: [Reliability; 6] = [
        Reliability::Half,
        Reliability::Percent90,
        Reliability::Percent95,
        Reliability::Percent99,
        Reliability::Percent999,
        Reliability::Percent9999,
    ];

    /// `1 - 0.08 z`: a scatter of the endurance limit of 8 percent.
    pub fn factor(self) -> f64 {
        let z = match self {
            Reliability::Half => 0.0,
            Reliability::Percent90 => 1.288,
            Reliability::Percent95 => 1.645,
            Reliability::Percent99 => 2.326,
            Reliability::Percent999 => 3.091,
            Reliability::Percent9999 => 3.719,
        };
        1.0 - 0.08 * z
    }
}

/// The formulas hold for 2.79 to 254 mm; smaller parts count as the first.
fn size_factor(d: f64) -> Result<f64, FatigueError> {
    positive(d, "the size")?;
    match d {
        d if d <= 2.79 => Ok(1.0),
        d if d <= 51.0 => Ok((1.24 * d.powf(-0.107)).min(1.0)),
        d if d <= 254.0 => Ok(1.51 * d.powf(-0.157)),
        _ => Err(FatigueError::BadInput("a size up to 254 mm")),
    }
}
