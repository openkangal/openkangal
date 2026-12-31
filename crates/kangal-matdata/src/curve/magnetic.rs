// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a material is magnetised by a field: the curve of soft iron
//! (docs/design/material-data.md).

use super::{blend, check_curves, neighbours, segment, CurveAt};
use crate::error::DataError;
use crate::table::line;
use crate::unit::{Dimension, Unit};
use crate::value::Quality;
use serde::{Deserialize, Serialize};

/// The permeability of empty space, V·s/(A·mm) (CODATA 2018).
const MU_0: f64 = 1.256_637_062_12e-9;

/// What the second numbers of the points are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FluxPart {
    /// All of the flux density, B.
    #[default]
    Whole,
    /// What the material adds to that of empty space, `J = B - μ0 H`, as
    /// tables of electrical steel give it.
    Polarization,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Magnetization {
    pub part: FluxPart,
    /// The unit of the flux densities.
    pub unit: Unit,
    /// Points `[field in A/m, flux density]`, both rising; (0, 0) may be left
    /// out.
    pub curves: Vec<CurveAt>,
    /// Of steel with a grain: the same across it, `curves` then being along
    /// it. Empty: the steel is alike in every direction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub across: Vec<CurveAt>,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

fn sample(points: &[[f64; 2]], x: f64) -> f64 {
    let (a, b) = segment(points, x);
    line((a[0], a[1]), (b[0], b[1]), x)
}

impl Magnetization {
    pub fn check(&self) -> Result<(), DataError> {
        if self.unit.dimension() != Dimension::FluxDensity {
            return Err(DataError::WrongUnit {
                unit: self.unit,
                needed: Dimension::FluxDensity,
            });
        }
        check_curves(&self.curves, 2)?;
        if !self.across.is_empty() {
            check_curves(&self.across, 2)?;
        }
        for p in self
            .curves
            .iter()
            .chain(&self.across)
            .flat_map(|c| &c.points)
        {
            if let Some(v) = p.iter().find(|v| **v < 0.0) {
                return Err(DataError::Negative(*v));
            }
            if (p[0] == 0.0) != (p[1] == 0.0) {
                return Err(DataError::NotFromNothing);
            }
        }
        let whole = |c: &CurveAt| self.whole(c).windows(2).any(|w| w[1][1] <= w[0][1]);
        match self.curves.iter().chain(&self.across).any(whole) {
            true => Err(DataError::FluxFalls),
            false => Ok(()),
        }
    }

    /// A curve in A/mm and V·s/mm², all of the flux density, from (0, 0) on.
    fn whole(&self, curve: &CurveAt) -> Vec<[f64; 2]> {
        let own = curve.points.iter().filter(|p| p[0] != 0.0).map(|&[h, b]| {
            let (h, b) = (h * 1e-3, self.unit.to_interface(b));
            match self.part {
                FluxPart::Whole => [h, b],
                FluxPart::Polarization => [h, b + MU_0 * h],
            }
        });
        std::iter::once([0.0; 2]).chain(own).collect()
    }

    /// `[field in A/mm, flux density in V·s/mm²]` at `t` kelvin, from (0, 0)
    /// on. Between two temperatures the flux density at the same field is
    /// linear.
    pub fn points_at(&self, t: f64) -> Result<Vec<[f64; 2]>, DataError> {
        self.check()?;
        self.between(&self.curves, t)
    }

    /// The same across the grain; `None` for steel without one.
    pub fn points_across_at(&self, t: f64) -> Result<Option<Vec<[f64; 2]>>, DataError> {
        self.check()?;
        match self.across.is_empty() {
            true => Ok(None),
            false => self.between(&self.across, t).map(Some),
        }
    }

    fn between(&self, curves: &[CurveAt], t: f64) -> Result<Vec<[f64; 2]>, DataError> {
        let (a, b, w) = neighbours(curves, t)?;
        let first = self.whole(&curves[a]);
        match a == b {
            true => Ok(first),
            false => blend(&first, &self.whole(&curves[b]), w, sample),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steel(part: FluxPart, points: &[[f64; 2]]) -> Magnetization {
        Magnetization {
            part,
            unit: Unit::Tesla,
            curves: vec![CurveAt::any(points)],
            across: Vec::new(),
            quality: Quality::User,
            source: String::new(),
            note: String::new(),
        }
    }

    #[test]
    fn a_polarization_gets_the_part_of_empty_space() {
        let points = [[100.0, 1.0], [10_000.0, 1.8]];
        let whole = steel(FluxPart::Whole, &points).points_at(293.15).unwrap();
        let part = steel(FluxPart::Polarization, &points);
        let part = part.points_at(293.15).unwrap();
        assert_eq!((whole[0], whole.len()), ([0.0, 0.0], 3));
        assert!((whole[2][0] - 10.0).abs() < 1e-12 && (whole[2][1] - 1.8e-6).abs() < 1e-18);
        // 10 kA/m in empty space: 12.6 mT.
        assert!((part[2][1] - whole[2][1] - 0.012_566e-6).abs() < 1e-11);
    }

    #[test]
    fn between_two_temperatures_the_flux_is_between() {
        let mut m = steel(FluxPart::Whole, &[[100.0, 1.0], [1000.0, 1.6]]);
        m.curves[0].temperature = Some(300.0);
        m.curves.push(CurveAt::at(
            500.0,
            &[[0.0, 0.0], [100.0, 0.8], [1000.0, 1.4]],
        ));
        let middle = m.points_at(400.0).unwrap();
        assert!((middle[1][1] - 0.9e-6).abs() < 1e-15);
        assert!(m.points_at(600.0).is_err());
    }

    #[test]
    fn a_grain_has_a_second_curve() {
        let mut m = steel(FluxPart::Whole, &[[10.0, 1.0], [100.0, 1.8]]);
        assert_eq!(m.points_across_at(293.15).unwrap(), None);
        m.across = vec![CurveAt::any(&[[100.0, 0.5], [1000.0, 1.3]])];
        let across = m.points_across_at(293.15).unwrap().unwrap();
        assert!((across[1][0] - 0.1).abs() < 1e-15 && (across[1][1] - 0.5e-6).abs() < 1e-18);
        m.across[0].points[1][1] = 0.4;
        assert_eq!(m.check().unwrap_err(), DataError::FluxFalls);
    }

    #[test]
    fn a_curve_that_falls_or_starts_elsewhere_is_refused() {
        let bad = |points: &[[f64; 2]]| steel(FluxPart::Whole, points).check().unwrap_err();
        assert_eq!(bad(&[[10.0, 1.0], [20.0, 0.9]]), DataError::FluxFalls);
        assert_eq!(bad(&[[0.0, 0.4], [20.0, 0.9]]), DataError::NotFromNothing);
        // A polarization may stay the same: the flux density still rises.
        let full = steel(FluxPart::Polarization, &[[10.0, 1.0], [20.0, 1.0]]);
        assert!(full.check().is_ok());
    }
}
