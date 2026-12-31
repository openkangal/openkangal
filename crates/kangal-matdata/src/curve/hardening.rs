// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress-strain curves and the hardening curve a plastic calculation reads:
//! true stress over plastic strain (docs/design/material-data.md).

use super::{blend, check_curves, neighbours, segment, CurveAt};
use crate::error::DataError;
use crate::table::line;
use crate::unit::{Dimension, Unit};
use crate::value::Quality;
use serde::{Deserialize, Serialize};

/// Plastic strains up to this count as the start of yielding.
const YIELD_STRAIN: f64 = 1e-5;
/// A plastic strain below minus this says that the elastic part of the curve
/// does not fit Young's modulus.
const MODULUS_MISFIT: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrainMeasure {
    /// Force over the first area, elongation over the first length. Usable up
    /// to the highest force only.
    Engineering,
    /// Force over the present area, logarithmic strain.
    True,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrainPart {
    /// Elastic and plastic strain together, as a tensile test gives it.
    Total,
    /// The plastic strain alone.
    Plastic,
}

/// What holds beyond the last strain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterEnd {
    #[default]
    Refuse,
    /// The stress stays: ideally plastic.
    Hold,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StressStrain {
    pub measure: StrainMeasure,
    pub strain: StrainPart,
    /// The unit of the stresses.
    pub unit: Unit,
    pub after_end: AfterEnd,
    /// Points `[strain, stress]`, strain rising.
    pub curves: Vec<CurveAt>,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// The hardening curve at one temperature.
#[derive(Clone, Debug, PartialEq)]
pub struct Hardening {
    /// `[plastic strain, true stress in MPa]`; the first is the yield stress
    /// at strain zero.
    pub points: Vec<[f64; 2]>,
    pub after_end: AfterEnd,
}

fn sample(points: &[[f64; 2]], x: f64) -> f64 {
    let (a, b) = segment(points, x);
    line((a[0], a[1]), (b[0], b[1]), x)
}

impl StressStrain {
    pub fn check(&self) -> Result<(), DataError> {
        if self.unit.dimension() != Dimension::Stress {
            return Err(DataError::WrongUnit {
                unit: self.unit,
                needed: Dimension::Stress,
            });
        }
        check_curves(&self.curves, 2)?;
        for p in self.curves.iter().flat_map(|c| &c.points) {
            if let Some(v) = p.iter().find(|v| **v < 0.0) {
                return Err(DataError::Negative(*v));
            }
        }
        let falls = |c: &CurveAt| c.points.windows(2).any(|w| w[1][1] < w[0][1]);
        if self.curves.iter().any(falls) {
            return Err(DataError::StressFalls);
        }
        Ok(())
    }

    /// The hardening curve at `t` kelvin. `young` gives Young's modulus (MPa)
    /// at a temperature; the elastic strain is taken off with it. Between two
    /// temperatures the stress of the same plastic strain is linear.
    pub fn hardening_at(
        &self,
        t: f64,
        young: impl Fn(f64) -> Result<f64, DataError>,
    ) -> Result<Hardening, DataError> {
        self.check()?;
        let (a, b, w) = neighbours(&self.curves, t)?;
        let read = |c: &CurveAt| self.plastic(c, young(c.temperature.unwrap_or(t))?);
        let first = read(&self.curves[a])?;
        let points = if a == b {
            first
        } else {
            blend(&first, &read(&self.curves[b])?, w, sample)?
        };
        Ok(Hardening {
            points,
            after_end: self.after_end,
        })
    }

    /// One curve as plastic strain and true stress in MPa.
    fn plastic(&self, curve: &CurveAt, e: f64) -> Result<Vec<[f64; 2]>, DataError> {
        if !(e.is_finite() && e > 0.0) {
            return Err(DataError::NotPositive(e));
        }
        let mut points: Vec<[f64; 2]> = curve
            .points
            .iter()
            .map(|&[strain, stress]| {
                let s = self.unit.to_interface(stress);
                match (self.measure, self.strain) {
                    (StrainMeasure::True, StrainPart::Plastic) => [strain, s],
                    (StrainMeasure::True, StrainPart::Total) => [strain - s / e, s],
                    (StrainMeasure::Engineering, part) => {
                        let total = match part {
                            StrainPart::Total => strain,
                            StrainPart::Plastic => strain + s / e,
                        };
                        let s = s * (1.0 + total);
                        [total.ln_1p() - s / e, s]
                    }
                }
            })
            .collect();
        // A point on the elastic line of engineering values leaves it by one
        // and a half times the square of its strain when it is made true: in
        // a strong alloy more than the misfit allowed.
        let bent = |s: f64| match self.measure {
            StrainMeasure::Engineering => 1.5 * (s / e).powi(2),
            StrainMeasure::True => 0.0,
        };
        if points.iter().any(|p| p[0] < -MODULUS_MISFIT - bent(p[1])) {
            return Err(DataError::NotOfThisModulus);
        }
        // Yielding starts at the last point without plastic strain; what is
        // before it is the elastic line.
        let start = points
            .iter()
            .rposition(|p| p[0] <= YIELD_STRAIN)
            .ok_or(DataError::NoYieldPoint)?;
        points.drain(..start);
        points[0][0] = 0.0;
        if points[0][1] <= 0.0 {
            return Err(DataError::NoYieldPoint);
        }
        if points.len() < 2 {
            return Err(DataError::TooFewPoints);
        }
        if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
            return Err(DataError::CurveNotRising);
        }
        Ok(points)
    }
}

impl Hardening {
    /// The yield stress (MPa) after a plastic strain, and the slope there
    /// (MPa per strain; at a corner the slope ahead).
    pub fn stress(&self, plastic_strain: f64) -> Result<(f64, f64), DataError> {
        if !(plastic_strain.is_finite() && plastic_strain >= 0.0) {
            return Err(DataError::BadArgument(plastic_strain));
        }
        let Some(&end) = self.points.last() else {
            return Err(DataError::TooFewPoints);
        };
        if plastic_strain >= end[0] && self.after_end == AfterEnd::Hold {
            return Ok((end[1], 0.0));
        }
        if plastic_strain > end[0] {
            return Err(DataError::BeyondCurve {
                strain: plastic_strain,
                last: end[0],
            });
        }
        if self.points.len() < 2 {
            return Err(DataError::TooFewPoints);
        }
        let (a, b) = segment(&self.points, plastic_strain);
        let slope = (b[1] - a[1]) / (b[0] - a[0]);
        Ok((sample(&self.points, plastic_strain), slope))
    }
}
