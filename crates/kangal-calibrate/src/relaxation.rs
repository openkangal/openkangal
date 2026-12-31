// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stress that falls while the specimen is held, as a sum of shares that
//! die away with a time each (a Prony series).

use crate::fit::{ends, CalibrationError, Curve, Fit};
use crate::least::not_negative;

/// The most branches the engine takes.
pub const MOST: usize = 6;

/// The series.
#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    /// The value at once: the unit of the measured ones.
    pub at_once: f64,
    /// `[share, time in s]`.
    pub branches: Vec<[f64; 2]>,
}

impl Series {
    /// What is left of the value at once after `time`.
    pub fn left(&self, time: f64) -> f64 {
        let gone = |b: &[f64; 2]| b[0] * (1.0 - (-time / b[1]).exp());
        1.0 - self.branches.iter().map(gone).sum::<f64>()
    }
}

/// Fits a series to points `[time in s, stress or modulus]` of a specimen
/// strained at once and held. The times of the branches lie evenly on the
/// logarithmic scale over the measured ones, so only the shares are searched
/// and none can be below zero.
pub fn fit(points: &[[f64; 2]], name: &str) -> Result<Fit<Series>, CalibrationError> {
    let mut points: Vec<[f64; 2]> = points.iter().copied().filter(|p| p[0] > 0.0).collect();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    if points.len() < 4 {
        return Err(CalibrationError::TooFew {
            needed: 4,
            given: points.len(),
        });
    }
    if !points
        .iter()
        .all(|p| p[1] > 0.0 && p[1].is_finite() && p[0].is_finite())
    {
        return Err(CalibrationError::Input(
            "every stress of a relaxation has to be above zero",
        ));
    }
    let (first, last) = ends(&points);
    let decades = (last / first).log10();
    if decades < 0.5 {
        return Err(CalibrationError::Missing(
            "the last time has to be well beyond the first one",
        ));
    }
    let count = ((1.5 * decades).ceil() as usize)
        .clamp(1, MOST)
        .min(points.len() - 2);
    let time = |k: usize| first * (last / first).powf((k as f64 + 0.5) / count as f64);
    let times: Vec<f64> = (0..count).map(time).collect();
    let (mut rows, mut values) = (Vec::new(), Vec::new());
    for [t, v] in &points {
        let row = times.iter().map(|own| (-t / own).exp() / v);
        rows.push(std::iter::once(1.0 / v).chain(row).collect::<Vec<f64>>());
        values.push(1.0);
    }
    let x = not_negative(&rows, &values)
        .ok_or(CalibrationError::NoFit("no series follows these points"))?;
    let at_once: f64 = x.iter().sum();
    if x[0] <= 0.0 {
        return Err(CalibrationError::NoFit(
            "the stress falls to nothing within the test: the material flows, which this law does \
             not describe",
        ));
    }
    let branches: Vec<[f64; 2]> = (x[1..].iter().zip(&times))
        .filter(|(x, _)| **x > 0.0)
        .map(|(x, t)| [x / at_once, *t])
        .collect();
    if branches.is_empty() {
        return Err(CalibrationError::NoFit("the stress does not fall"));
    }
    let measured = vec![Curve {
        name: name.to_owned(),
        points,
    }];
    let law = Series { at_once, branches };
    let out = Fit::judged(law, measured, |law, _, t| law.at_once * law.left(t));
    Ok(out.note(format!(
        "Measured from {first:.3} to {last:.3} s. What relaxes faster is not seen, and after the \
         last time the stress is taken to stay."
    )))
}
