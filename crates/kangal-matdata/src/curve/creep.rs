// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep rupture: tests, and the curve of Larson and Miller through them
//! (docs/design/material-data.md, "Creep").

use super::{check_curves, CurveAt};
use crate::error::DataError;
use crate::table::check_temperature;
use crate::unit::{Dimension, Unit};
use crate::value::Quality;
use serde::{Deserialize, Serialize};

/// The creep rupture strength of a material. Tests and curve may both be
/// given: the curve counts then.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreepRupture {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<RuptureTests>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master: Option<MasterCurve>,
}

/// Times to rupture as they were measured.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuptureTests {
    /// The unit of the stresses.
    pub unit: Unit,
    /// For each temperature the points `[hours, stress]`, hours rising; one
    /// is enough.
    pub curves: Vec<CurveAt>,
    /// The constant C to read them with; not given: the best fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constant: Option<f64>,
    /// The standard error of lg t that the points do not show themselves,
    /// as between the lots of which they are the mean; 0: not known.
    #[serde(default)]
    pub scatter: f64,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// All temperatures on one curve: the stress over `P = T (C + lg t)`, with T
/// in kelvin and t in hours.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MasterCurve {
    /// C; about 20 for many metals.
    pub constant: f64,
    /// The unit of the stresses.
    pub unit: Unit,
    /// `[stress, P in K]`, stress rising, P falling.
    pub points: Vec<[f64; 2]>,
    /// The lowest and the highest temperature of the tests, K.
    pub temperatures: [f64; 2],
    /// The standard error of lg t; 0: not known.
    #[serde(default)]
    pub scatter: f64,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

fn check_unit(unit: Unit) -> Result<(), DataError> {
    match unit.dimension() {
        Dimension::Stress => Ok(()),
        _ => Err(DataError::WrongUnit {
            unit,
            needed: Dimension::Stress,
        }),
    }
}

fn check_scatter(s: f64) -> Result<(), DataError> {
    match s.is_finite() && s >= 0.0 {
        true => Ok(()),
        false => Err(DataError::Negative(s)),
    }
}

fn check_constant(c: f64) -> Result<(), DataError> {
    match c.is_finite() && c > 0.0 {
        true => Ok(()),
        false => Err(DataError::NotPositive(c)),
    }
}

/// No test is as hot as `t`? Colder is on the safe side.
fn check_heat(t: f64, max: f64) -> Result<(), DataError> {
    check_temperature(t)?;
    match t > max + 1e-6 {
        true => Err(DataError::HotterThanTests { at: t, max }),
        false => Ok(()),
    }
}

impl CreepRupture {
    pub fn is_empty(&self) -> bool {
        self.tests.is_none() && self.master.is_none()
    }

    pub fn check(&self) -> Result<(), DataError> {
        self.tests.iter().try_for_each(RuptureTests::check)?;
        self.master.iter().try_for_each(MasterCurve::check)
    }

    /// Can it be asked at `t` kelvin?
    pub(crate) fn try_at(&self, t: f64) -> Result<(), DataError> {
        self.check()?;
        match (&self.master, &self.tests) {
            (Some(m), _) => check_heat(t, m.temperatures[1]),
            (None, Some(tests)) => {
                let hottest = tests.curves.iter().filter_map(|c| c.temperature);
                check_heat(t, hottest.fold(0.0, f64::max))
            }
            (None, None) => Err(DataError::NotGiven),
        }
    }

    /// The temperatures of the tests, K.
    pub(crate) fn kelvins(&self) -> Vec<f64> {
        let tests = self.tests.iter().flat_map(|t| &t.curves);
        let ends = self.master.iter().flat_map(|m| m.temperatures);
        tests.filter_map(|c| c.temperature).chain(ends).collect()
    }
}

impl RuptureTests {
    pub fn check(&self) -> Result<(), DataError> {
        check_unit(self.unit)?;
        check_curves(&self.curves, 1)?;
        self.constant.map_or(Ok(()), check_constant)?;
        check_scatter(self.scatter)?;
        if self.curves.iter().any(|c| c.temperature.is_none()) {
            return Err(DataError::TestTemperature);
        }
        let mut numbers = self.curves.iter().flat_map(|c| &c.points).flatten();
        match numbers.find(|v| **v <= 0.0) {
            Some(v) => Err(DataError::NotPositive(*v)),
            None => Ok(()),
        }
    }

    /// Every test as temperature (K), stress (MPa) and hours.
    pub fn all(&self) -> Vec<[f64; 3]> {
        let of = |c: &CurveAt| {
            let t = c.temperature.unwrap_or(0.0);
            let row = move |p: &[f64; 2]| [t, self.unit.to_interface(p[1]), p[0]];
            c.points.iter().map(row).collect::<Vec<_>>()
        };
        self.curves.iter().flat_map(of).collect()
    }
}

impl MasterCurve {
    pub fn check(&self) -> Result<(), DataError> {
        check_unit(self.unit)?;
        check_constant(self.constant)?;
        check_curves(&[CurveAt::any(&self.points)], 2)?;
        if let Some(v) = self.points.iter().flatten().find(|v| **v <= 0.0) {
            return Err(DataError::NotPositive(*v));
        }
        if self.points.windows(2).any(|w| w[1][1] >= w[0][1]) {
            return Err(DataError::LifeRises);
        }
        let [low, high] = self.temperatures;
        check_temperature(low)?;
        check_temperature(high)?;
        if low > high {
            return Err(DataError::TemperaturesNotRising);
        }
        check_scatter(self.scatter)
    }

    /// The points `[stress in MPa, P in K]`.
    pub fn points_in_mpa(&self) -> Vec<[f64; 2]> {
        let row = |p: &[f64; 2]| [self.unit.to_interface(p[0]), p[1]];
        self.points.iter().map(row).collect()
    }
}
