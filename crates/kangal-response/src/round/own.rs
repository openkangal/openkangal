// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the equal wheel does when it is left to itself with its damping and
//! with a stream that may feed it: a wave goes as `exp(i w t)`, and the
//! imaginary part of `w` over its size is the part of the critical damping it
//! has. Below zero the swing grows by itself.

use super::dense::solve;
use super::{Driven, RoundModel};
use crate::{Complex, ResponseError};

/// Steps to the free motions.
const ROUNDS: usize = 100;
/// They are found when a step changes them by less than this part.
const STILL: f64 = 1e-11;
/// No step is longer than this part of the frequency.
const LONGEST: f64 = 0.05;

/// A free motion of the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own {
    /// rad/s.
    pub omega: f64,
    /// The part of the critical damping; below zero it grows.
    pub damping: f64,
}

impl RoundModel {
    /// The free motions of the waves of `d` with all that acts on them, by
    /// the order of [`RoundModel::frequencies_of`].
    ///
    /// All zeros of the determinant are drawn near together, each kept off
    /// the others (Ehrlich, Aberth): so two that lie close are both found.
    pub fn own(&self, d: Driven) -> Result<Vec<Own>, ResponseError> {
        let block = self.block(d);
        // At first as if every motion were alone.
        let alone = |((i, w), wave): ((usize, f64), &usize)| {
            let more = self.damped(*wave) - self.waves[*wave].omega2.into();
            let more = more - self.blown(*wave, *wave, d.back);
            // Never two at one place.
            Complex::new(w, 1e-6 * w * i as f64) + more * (0.5 / w)
        };
        let still = self.frequencies_of(d)?;
        let mut all: Vec<Complex> = (still.into_iter().enumerate())
            .zip(&block)
            .map(alone)
            .collect();
        for _ in 0..ROUNDS {
            let mut most = 0.0;
            for i in 0..all.len() {
                let own = all[i];
                let Some(mut push) = self.slope(d, &block, own) else {
                    // Exactly on it.
                    continue;
                };
                for other in all.iter().enumerate().filter(|o| o.0 != i) {
                    push = push - Complex::ONE / (own - *other.1);
                }
                // The zeros with the frequency below zero belong to the
                // mirrored motion: no step goes that far.
                let step = Complex::ONE / push;
                let long = step.amplitude() / (LONGEST * own.amplitude());
                let step = step * (1.0 / long.max(1.0));
                all[i] = own - step;
                most = kangal_field::larger(most, step.amplitude() / own.amplitude());
            }
            if most <= STILL {
                let found = |w: Complex| Own {
                    omega: w.re,
                    damping: w.im / w.amplitude(),
                };
                return Ok(all.into_iter().map(found).collect());
            }
        }
        Err(ResponseError::BadValue("the free motions of the wheel"))
    }

    /// How fast the determinant of the equations changes with the frequency,
    /// over itself; `None` where it is zero.
    fn slope(&self, d: Driven, block: &[usize], omega: Complex) -> Option<Complex> {
        let equations = self.equations(d, block, omega, true);
        let mut sum = Complex::ZERO;
        for (j, b) in block.iter().enumerate() {
            let column = |a: &usize| {
                let own = if a == b { omega * 2.0 } else { Complex::ZERO };
                self.whirl(*a, *b, d.back, Complex::ONE) - own
            };
            sum += solve(equations.clone(), block.iter().map(column).collect())?[j];
        }
        sum.amplitude().is_finite().then_some(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ways, Wave};
    use super::*;

    fn one(stream: Complex) -> RoundModel {
        RoundModel {
            count: 9,
            waves: vec![Wave {
                diameters: 2,
                omega2: 1.0,
            }],
            turning: Vec::new(),
            elastic: Vec::new(),
            damping: 1e-9,
            stream: [vec![stream], vec![stream.conjugate()]],
        }
    }

    /// `w² = 1 - A`.
    #[test]
    fn a_stream_damps_one_way_and_feeds_the_other() {
        let model = one(Complex::new(0.02, -0.03));
        let own = ways(2, 9).map(|d| model.own(d).unwrap()[0]);
        let [calm, fed] = <[Own; 2]>::try_from(own.collect::<Vec<_>>()).unwrap();
        assert!((calm.damping - 0.015_300_7).abs() < 1e-7, "{calm:?}");
        assert!((calm.omega - 0.990_065).abs() < 1e-6, "{calm:?}");
        assert!((fed.damping + 0.015_300_7).abs() < 1e-7, "{fed:?}");
    }

    #[test]
    fn a_wave_that_stands_has_one_way() {
        assert_eq!([0, 1, 4].map(|d| ways(d, 8).count()), [1, 2, 1]);
    }

    /// Two motions that lie close and push each other: the roots of the
    /// quadratic of their squares.
    #[test]
    fn close_motions_are_found_together() {
        let c = Complex::new;
        let mut model = one(Complex::ZERO);
        model.waves.push(Wave {
            diameters: 2,
            omega2: 1.02,
        });
        let push = c(0.0, 0.02);
        model.stream = [vec![Complex::ZERO, push, push, Complex::ZERO], Vec::new()];
        let d = ways(2, 9).next().unwrap();
        let own = model.own(d).unwrap();
        // (1 - s)(1.02 - s) = push² = -4e-4: s = 1.01 +- i sqrt(3e-4).
        for o in &own {
            let want = 0.5 * 3e-4_f64.sqrt() / 1.01;
            assert!((o.damping.abs() - want).abs() < 1e-3 * want, "{o:?}");
        }
    }
}
