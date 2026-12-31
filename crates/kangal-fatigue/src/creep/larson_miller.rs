// SPDX-License-Identifier: AGPL-3.0-or-later
//! Time to rupture by the parameter of Larson and Miller,
//! `P = T (C + lg t)`: all temperatures of a material fall on one curve of
//! the stress over P.

use super::least_squares::fit;
use super::Origin;
use crate::error::{positive, FatigueError};

/// The strength of a material against creep rupture. With times to one
/// percent of strain in place of times to rupture it gives those.
#[derive(Clone, Debug, PartialEq)]
pub struct LarsonMiller {
    /// C, with the time in hours; about 20 for many metals.
    pub constant: f64,
    /// `[stress in MPa, P in K]`, stress rising, P falling. Between them P
    /// is straight over the logarithm of the stress.
    pub points: Vec<[f64; 2]>,
    /// The temperatures of the tests, K.
    pub temperatures: [f64; 2],
    /// The standard error of lg t; 0 when not known.
    pub scatter: f64,
    pub origin: Origin,
}

/// One creep rupture test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuptureTest {
    /// K.
    pub temperature: f64,
    /// MPa.
    pub stress: f64,
    pub hours: f64,
}

/// Points taken from a fitted curve.
const SAMPLES: usize = 16;

impl LarsonMiller {
    /// The curve through every test, for a known constant. Tests at one
    /// stress are averaged.
    pub fn through(
        tests: &[RuptureTest],
        constant: f64,
        origin: Origin,
    ) -> Result<LarsonMiller, FatigueError> {
        check_tests(tests)?;
        let mut sorted = tests.to_vec();
        sorted.sort_by(|a, b| a.stress.total_cmp(&b.stress));
        let points = sorted
            .chunk_by(|a, b| a.stress == b.stress)
            .map(|same| {
                let sum: f64 = same.iter().map(|t| t.parameter(constant)).sum();
                [same[0].stress, sum / same.len() as f64]
            })
            .collect();
        Self::checked(LarsonMiller {
            constant,
            points,
            temperatures: range(tests.iter().map(|t| t.temperature)),
            scatter: 0.0,
            origin,
        })
    }

    /// The constant and a parabola of P over the logarithm of the stress that
    /// fit lg t of the tests best. Needs tests at two or more temperatures
    /// and three or more stresses.
    pub fn fitted(tests: &[RuptureTest], origin: Origin) -> Result<LarsonMiller, FatigueError> {
        check_tests(tests)?;
        let rows: Vec<[f64; 4]> = (tests.iter())
            .map(|t| {
                let (x, k) = (t.stress.log10(), 1000.0 / t.temperature);
                [-1.0, k, k * x, k * x * x]
            })
            .collect();
        let values: Vec<f64> = tests.iter().map(|t| t.hours.log10()).collect();
        let undetermined = FatigueError::BadInput(
            "creep tests at two or more temperatures and three or more stresses",
        );
        let [constant, a, b, c] = fit(&rows, &values).ok_or(undetermined)?;
        let [low, high] = range(tests.iter().map(|t| t.stress));
        let points = (0..=SAMPLES)
            .map(|i| {
                let stress = low * (high / low).powf(i as f64 / SAMPLES as f64);
                let x = stress.log10();
                [stress, 1000.0 * (a + x * (b + x * c))]
            })
            .collect();
        let mut out = Self::checked(LarsonMiller {
            constant,
            points,
            temperatures: range(tests.iter().map(|t| t.temperature)),
            scatter: 0.0,
            origin,
        })?;
        let off = |t: &RuptureTest| {
            (out.hours(t.stress, t.temperature).log10() - t.hours.log10()).powi(2)
        };
        let free = tests.len().saturating_sub(4).max(1);
        out.scatter = (tests.iter().map(off).sum::<f64>() / free as f64).sqrt();
        Ok(out)
    }

    fn checked(self) -> Result<LarsonMiller, FatigueError> {
        self.check()?;
        Ok(self)
    }

    pub(super) fn check(&self) -> Result<(), FatigueError> {
        positive(self.constant, "the constant of the creep parameter")?;
        let numbers = |p: &[f64; 2]| p.iter().all(|v| v.is_finite() && *v > 0.0);
        if self.points.len() < 2 || !self.points.iter().all(numbers) {
            return Err(FatigueError::BadInput(
                "two or more points on the creep rupture curve",
            ));
        }
        if (self.points.windows(2)).any(|w| w[1][0] <= w[0][0] || w[1][1] >= w[0][1]) {
            return Err(FatigueError::BadInput(
                "a creep rupture curve whose life falls with the stress",
            ));
        }
        if !(self.scatter.is_finite() && self.scatter >= 0.0) {
            return Err(FatigueError::BadInput("the scatter of the creep tests"));
        }
        Ok(())
    }

    /// The curve that nearly all tests stay above: the mean less `errors`
    /// standard errors of lg t; 1.65 is usual.
    pub fn lowered(&self, errors: f64) -> LarsonMiller {
        LarsonMiller {
            // lg t = P / T - C: a larger C takes the same off everywhere.
            constant: self.constant + errors * self.scatter,
            ..self.clone()
        }
    }

    /// P at a stress; the end pieces go on outside the points.
    fn parameter(&self, stress: f64) -> f64 {
        let i = (self.points.partition_point(|p| p[0] <= stress)).clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        a[1] + (b[1] - a[1]) * (stress / a[0]).ln() / (b[0] / a[0]).ln()
    }

    /// Hours to rupture at a stress and a temperature; infinite without
    /// stress.
    pub fn hours(&self, stress: f64, temperature: f64) -> f64 {
        if stress <= 0.0 {
            return f64::INFINITY;
        }
        10f64.powf(self.parameter(stress) / temperature - self.constant)
    }

    /// The stress that breaks after `hours` at a temperature.
    pub fn strength(&self, hours: f64, temperature: f64) -> f64 {
        let wanted = temperature * (self.constant + hours.log10());
        let i = (self.points)
            .partition_point(|p| p[1] >= wanted)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        a[0] * (b[0] / a[0]).powf((wanted - a[1]) / (b[1] - a[1]))
    }

    /// Whether tests stand behind this stress and temperature.
    pub fn covers(&self, stress: f64, temperature: f64) -> bool {
        let last = self.points.len() - 1;
        let within = |x: f64, lo: f64, hi: f64| x >= lo * (1.0 - 1e-9) && x <= hi * (1.0 + 1e-9);
        within(stress, self.points[0][0], self.points[last][0])
            && within(temperature, self.temperatures[0], self.temperatures[1])
    }
}

impl RuptureTest {
    fn parameter(&self, constant: f64) -> f64 {
        self.temperature * (constant + self.hours.log10())
    }
}

fn check_tests(tests: &[RuptureTest]) -> Result<(), FatigueError> {
    if tests.is_empty() {
        return Err(FatigueError::BadInput("at least one creep test"));
    }
    for t in tests {
        positive(t.temperature, "the temperature of a creep test, in kelvin")?;
        positive(t.stress, "the stress of a creep test")?;
        positive(t.hours, "the hours of a creep test")?;
    }
    Ok(())
}

fn range(values: impl Iterator<Item = f64> + Clone) -> [f64; 2] {
    [
        values.clone().fold(f64::INFINITY, f64::min),
        values.fold(f64::NEG_INFINITY, f64::max),
    ]
}
