// SPDX-License-Identifier: AGPL-3.0-or-later
//! Currents and voltages that are switched: a square wave with slanted edges,
//! as the sum of its sines (docs/design/electro.md, "Chopped currents").
//!
//! With `r` the part of the period an edge takes, wave `n` = 1, 3, 5, ... of a
//! square of the height `I` has the effective value
//! `4 I / (√2 π n) · sin(π n r) / (π n r)`. What does not change with the
//! field lets every wave make its heat by itself. It is computed at the waves
//! 1, 3, 5, 9, 17, ... and in between runs as a power of the frequency in each
//! element.

use crate::AnalysisError;
use std::f64::consts::{PI, SQRT_2};

/// The heat of some of the waves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaveHeat {
    /// Hz, from the first to the last of them.
    pub from: f64,
    pub to: f64,
    /// W.
    pub heat: f64,
    /// The elements over the skin at the last one.
    pub skin_ratio: Option<f64>,
}

/// The heat once the last waves added make less than this part of it.
const LEFT: f64 = 5e-4;
/// The last wave there may be.
const MOST: usize = 1 << 13;

/// The effective value of wave `n` of a square of the height 1.
pub(super) fn wave(n: usize, edge: f64) -> f64 {
    let n = n as f64;
    let slant = PI * n * edge;
    let slant = if slant > 0.0 {
        slant.sin() / slant
    } else {
        1.0
    };
    4.0 / (SQRT_2 * PI * n) * slant
}

/// `a` at 1 and `b` at `end`: the value between them at the logarithm `at`, by
/// a power where there is one.
fn between([a, b]: [f64; 2], at: f64, end: f64) -> f64 {
    let part = at / end;
    match a > 0.0 && b > 0.0 {
        true => a * ((b / a).ln() * part).exp(),
        false => a + part * (b - a),
    }
}

/// W/mm³ of all waves in each element, and how it comes together. `at`: the
/// heat in each element and the elements over the skin with the first wave at
/// so many times its frequency.
pub(super) fn chopped(
    edge: f64,
    frequency: f64,
    volume: &[f64],
    at: &mut dyn FnMut(usize) -> Result<(Vec<f64>, Option<f64>), AnalysisError>,
) -> Result<(Vec<f64>, Vec<WaveHeat>), AnalysisError> {
    let watts = |heat: &[f64]| heat.iter().zip(volume).map(|(h, v)| h * v).sum::<f64>();
    let (mut before, ratio) = at(1)?;
    let mut sum = before.clone();
    let mut waves = vec![WaveHeat {
        from: frequency,
        to: frequency,
        heat: watts(&sum),
        skin_ratio: ratio,
    }];
    let (mut first, mut last) = (1, 3);
    loop {
        let (now, skin_ratio) = at(last)?;
        let end = (last as f64 / first as f64).ln();
        let all: Vec<(f64, f64)> = (first + 2..=last)
            .step_by(2)
            .map(|n| {
                let size = wave(n, edge) / wave(1, edge);
                ((n as f64 / first as f64).ln(), size * size)
            })
            .collect();
        let added: Vec<f64> = (before.iter().zip(&now))
            .map(|(a, b)| {
                all.iter()
                    .map(|(at, s)| s * between([*a, *b], *at, end))
                    .sum()
            })
            .collect();
        sum.iter_mut().zip(&added).for_each(|(s, a)| *s += a);
        let heat = watts(&added);
        waves.push(WaveHeat {
            from: frequency * (first + 2) as f64,
            to: frequency * last as f64,
            heat,
            skin_ratio,
        });
        if last > 3 && heat <= LEFT * watts(&sum) {
            return Ok((sum, waves));
        }
        if last >= MOST {
            return Err(AnalysisError::Condition(
                "the waves of a current with edges that steep do not come to an end: type a \
                 larger part of the period for an edge"
                    .into(),
            ));
        }
        before = now;
        first = last;
        last = 2 * last - 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The heat of a round wire against that of a steady current, by the
    /// series of its Bessel functions; `x`: its radius in skins.
    fn round_wire(x: f64) -> f64 {
        // R/R0 = Re(z J0(z) / 2 J1(z)), z = (1 - j) x, by the fraction of
        // the quotient from its end on.
        let square = [0.0, -2.0 * x * x];
        let terms = 20 + (2.0 * x) as usize;
        let over = |[a, b]: [f64; 2]| {
            let size = a * a + b * b;
            [
                (square[0] * a + square[1] * b) / size,
                (square[1] * a - square[0] * b) / size,
            ]
        };
        let mut t = [2.0 * terms as f64, 0.0];
        for n in (1..terms).rev() {
            let next = over(t);
            t = [2.0 * n as f64 - next[0], -next[1]];
        }
        0.5 * t[0]
    }

    /// Copper of 1 mm at 100 kHz: against the heat of the same effective
    /// current if it were steady.
    #[test]
    fn a_square_current_in_a_round_wire() {
        let skins = |n: usize| 0.5 / 0.208_980_7 * (n as f64).sqrt();
        for (edge, wanted) in [(0.01, 1.7511), (0.05, 1.6204)] {
            let first = wave(1, edge).powi(2);
            let mut at = |n: usize| Ok((vec![first * round_wire(skins(n))], None));
            let (heat, waves) = chopped(edge, 1e5, &[1.0], &mut at).unwrap();
            // The square of its effective value.
            let ratio = heat[0] / (1.0 - 4.0 * edge / 3.0);
            assert!(
                (ratio / wanted - 1.0).abs() < 1e-3,
                "{edge}: {ratio} instead of {wanted}"
            );
            assert!((waves[0].heat - first * round_wire(skins(1))).abs() < 1e-12);
            assert!((waves[1].to - 3e5).abs() < 1e-6);
        }
        assert!((round_wire(skins(1)) - 1.4498).abs() < 1e-3);
    }

    #[test]
    fn a_wire_as_in_the_tables() {
        // A radius of 4.785 skins.
        assert!((round_wire(4.785_13) - 2.661_633).abs() < 1e-5);
        assert!((round_wire(1e-3) - 1.0).abs() < 1e-9);
    }

    /// The waves of a square add up to its own effective value.
    #[test]
    fn all_waves_together_are_the_square() {
        let all: f64 = (1..200_001).step_by(2).map(|n| wave(n, 0.0).powi(2)).sum();
        assert!((all - 1.0).abs() < 1e-5);
    }
}
