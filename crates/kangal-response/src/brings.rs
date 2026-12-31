// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which motion brings how much of the value at one place.

use crate::patterns::fits;
use crate::{Complex, ResponseError, Symmetric};

/// Of a place that swings at one frequency: the part each pattern has in how
/// far it goes. `patterns`: its numbers along the axes, each with one for every
/// pattern. The parts add up to 1; a negative one holds against the others.
pub fn shares_of_swing(
    patterns: &[Vec<f64>],
    weights: &[Complex],
) -> Result<Vec<f64>, ResponseError> {
    let mut out = vec![0.0; weights.len()];
    let mut whole = 0.0;
    for axis in patterns {
        fits(axis.len(), weights.len())?;
        let parts: Vec<Complex> = weights.iter().zip(axis).map(|(w, p)| *w * *p).collect();
        let sum = parts.iter().fold(Complex::ZERO, |s, p| s + *p);
        whole += sum.along(sum);
        (out.iter_mut().zip(&parts)).for_each(|(o, p)| *o += p.along(sum));
    }
    Ok(over(out, whole))
}

/// The same of the mean square under a random vibration, whose weights go
/// `together` ([`crate::Random::together`]).
pub fn shares_of_random(
    patterns: &[Vec<f64>],
    together: &Symmetric,
) -> Result<Vec<f64>, ResponseError> {
    let count = together.size();
    let mut out = vec![0.0; count];
    for axis in patterns {
        fits(axis.len(), count)?;
        for (i, o) in out.iter_mut().enumerate() {
            let with = |(j, p): (usize, &f64)| p * together.at(i, j);
            *o += axis[i] * axis.iter().enumerate().map(with).sum::<f64>();
        }
    }
    let whole = out.iter().sum();
    Ok(over(out, whole))
}

/// Nothing moves: nothing brings anything.
fn over(mut parts: Vec<f64>, whole: f64) -> Vec<f64> {
    let by = if whole > 0.0 { 1.0 / whole } else { 0.0 };
    parts.iter_mut().for_each(|p| *p *= by);
    parts
}
