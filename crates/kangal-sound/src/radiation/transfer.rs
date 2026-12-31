// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sound of a body that swings in a few patterns, at any number of
//! frequencies. How much each pattern takes part has sharp peaks at the
//! resonances of the body; what a pattern of fixed size sends out changes
//! slowly with the frequency. So the integral equation is solved at a few
//! frequencies only, and polynomials through them (at Chebyshev's places)
//! give the rest. Design: `docs/design/sound.md`, "Many frequencies".

use super::equation::pressures;
use super::outside::Radiator;
use super::skin::Skin;
use crate::{Medium, SoundError};
use kangal_field::vec3::{norm, sub, V3};
use kangal_linsolve::c64;
use std::f64::consts::{PI, TAU};

/// What patterns of the motion do, between two frequencies.
#[derive(Clone, Debug)]
pub struct Transfer {
    range: [f64; 2],
    speed: f64,
    patterns: usize,
    /// The distances of the points from the middle of the skin.
    away: Vec<f64>,
    /// Coefficients of the polynomials. For each power first the products of
    /// the patterns, by rows, then for each point the pressures by pattern,
    /// all per velocity of one.
    series: Vec<Vec<c64>>,
    /// How large the last coefficients are beside the largest value: the
    /// error to be expected.
    pub doubt: f64,
}

/// How much each pattern takes part at a frequency, as displacements.
#[derive(Clone, Debug)]
pub struct Swing {
    pub frequency: f64,
    pub weights: Vec<c64>,
}

/// Frequencies at which the equation is solved, at least.
const LEAST: usize = 5;
/// More of them for each radian of phase over the size of the skin.
const PER_RADIAN: f64 = 1.5;

impl Transfer {
    /// `patterns`: how far each piece moves out along its normal, for each
    /// pattern. `points` lie outside the skin.
    pub fn of(
        skin: &Skin,
        medium: &Medium,
        patterns: &[Vec<f64>],
        points: &[V3],
        range: [f64; 2],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Transfer, SoundError> {
        let [low, high] = range;
        if !(low > 0.0 && high >= low && high.is_finite()) {
            return Err(SoundError::BadValue("the range of frequencies".into()));
        }
        let phase = TAU * (high - low) / medium.speed * skin.radius;
        let count = if high > low {
            LEAST + (PER_RADIAN * phase).ceil() as usize
        } else {
            1
        };
        let moved: Vec<Vec<c64>> = (patterns.iter())
            .map(|p| p.iter().map(|u| c64::new(*u, 0.0)).collect())
            .collect();
        let away: Vec<f64> = points.iter().map(|p| norm(sub(*p, skin.centre))).collect();
        let mut values = Vec::with_capacity(count);
        for i in 0..count {
            let t = (PI * (i as f64 + 0.5) / count as f64).cos();
            let f = 0.5 * (low + high) + 0.5 * (high - low) * t;
            // Of a velocity of one: what a displacement does has a power of
            // the frequency more, which `at` puts back.
            let found = pressures(skin, medium, &moved, f, stopped)?;
            let mut own = Vec::with_capacity(moved.len() * (moved.len() + points.len()));
            for p in &found {
                for v in patterns {
                    let mut sum = c64::default();
                    for ((p, v), piece) in p.iter().zip(v).zip(&skin.pieces) {
                        sum += *p * (v * piece.area);
                    }
                    own.push(sum);
                }
            }
            let mut at_points = Vec::with_capacity(moved.len());
            for (velocity, pressure) in moved.iter().zip(found) {
                let one = Radiator {
                    skin,
                    medium: *medium,
                    frequency: f,
                    velocity: velocity.clone(),
                    pressure,
                };
                at_points.push(one.at(points));
            }
            // The way to the point turns the phase quickly: that is taken out.
            for (i, r) in away.iter().enumerate() {
                let turn = c64::from_polar(1.0, TAU * f / medium.speed * r);
                own.extend(at_points.iter().map(|p| p[i] * turn));
            }
            values.push(own);
        }
        let series = coefficients(&values);
        let doubt = doubt(&series);
        if doubt.is_nan() {
            return Err(SoundError::Solve(
                "the sound outside comes out as no number: look for pieces of the skin without \
                 an area"
                    .into(),
            ));
        }
        Ok(Transfer {
            range,
            speed: medium.speed,
            patterns: patterns.len(),
            away,
            doubt,
            series,
        })
    }

    /// The products and pressures at a frequency for velocities of one.
    fn values(&self, frequency: f64) -> Result<Vec<c64>, SoundError> {
        let [low, high] = self.range;
        let slack = 1e-9 * high;
        if !(low - slack..=high + slack).contains(&frequency) {
            return Err(SoundError::BadValue(format!(
                "a frequency of {frequency:.4} Hz outside the range"
            )));
        }
        let t = if high > low {
            ((2.0 * frequency - low - high) / (high - low)).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let angle = t.acos();
        let mut out = vec![c64::default(); self.series[0].len()];
        for (n, c) in self.series.iter().enumerate() {
            let by = (n as f64 * angle).cos();
            out.iter_mut().zip(c).for_each(|(o, c)| *o += *c * by);
        }
        Ok(out)
    }

    pub(super) fn patterns(&self) -> usize {
        self.patterns
    }

    /// Lowest and highest frequency.
    pub fn range(&self) -> [f64; 2] {
        self.range
    }

    /// By rows the integrals over the skin of the pressure one pattern makes
    /// times another one, for a velocity of one.
    pub(super) fn products(&self, frequency: f64) -> Result<Vec<c64>, SoundError> {
        let mut out = self.values(frequency)?;
        out.truncate(self.patterns * self.patterns);
        Ok(out)
    }

    /// The power sent out.
    pub fn power(&self, swing: &Swing) -> Result<f64, SoundError> {
        let (v, n) = (self.velocities(swing)?, self.patterns);
        let values = self.values(swing.frequency)?;
        let mut sum = 0.0;
        for (i, a) in v.iter().enumerate() {
            for (j, b) in v.iter().enumerate() {
                sum += 0.5 * (*a * values[i * n + j] * b.conj()).re;
            }
        }
        Ok(sum)
    }

    /// The pressures at the points.
    pub fn at(&self, swing: &Swing) -> Result<Vec<c64>, SoundError> {
        let (v, n) = (self.velocities(swing)?, self.patterns);
        let values = self.values(swing.frequency)?;
        let k = TAU * swing.frequency / self.speed;
        let of = |(i, r): (usize, &f64)| {
            let own = &values[n * n + i * n..][..n];
            let mut sum = c64::default();
            v.iter().zip(own).for_each(|(v, p)| sum += *v * *p);
            sum * c64::from_polar(1.0, -k * r)
        };
        Ok(self.away.iter().enumerate().map(of).collect())
    }

    fn velocities(&self, swing: &Swing) -> Result<Vec<c64>, SoundError> {
        if swing.weights.len() != self.patterns {
            return Err(SoundError::BadValue("the number of patterns".into()));
        }
        let by = c64::new(0.0, TAU * swing.frequency);
        Ok(swing.weights.iter().map(|w| by * *w).collect())
    }

    /// Frequencies at which the equation was solved.
    pub fn solutions(&self) -> usize {
        self.series.len()
    }
}

/// Of the polynomials through values at Chebyshev's places.
fn coefficients(values: &[Vec<c64>]) -> Vec<Vec<c64>> {
    let count = values.len();
    let of = |n: usize| {
        let mut out = vec![c64::default(); values[0].len()];
        let whole = if n == 0 { 1.0 } else { 2.0 } / count as f64;
        for (i, v) in values.iter().enumerate() {
            let by = whole * (PI * n as f64 * (i as f64 + 0.5) / count as f64).cos();
            out.iter_mut().zip(v).for_each(|(o, v)| *o += *v * by);
        }
        out
    };
    (0..count).map(of).collect()
}

/// The two last coefficients beside the first, for the value where that is
/// worst but still counts.
fn doubt(series: &[Vec<c64>]) -> f64 {
    let n = series.len();
    if n < 3 {
        return 0.0;
    }
    let size = |i: usize| {
        series
            .iter()
            .map(|c| c[i].norm())
            .fold(0.0, kangal_field::larger)
    };
    let sizes: Vec<f64> = (0..series[0].len()).map(size).collect();
    let largest = sizes.iter().copied().fold(0.0, kangal_field::larger);
    let of = |(i, size): (usize, &f64)| {
        let last = series[n - 1][i].norm() + series[n - 2][i].norm();
        last / size.max(1e-3 * largest)
    };
    if largest != 0.0 {
        sizes
            .iter()
            .enumerate()
            .map(of)
            .fold(0.0, kangal_field::larger)
    } else {
        0.0
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
