// SPDX-License-Identifier: AGPL-3.0-or-later
//! Random numbers that are the same on every computer for the same seed.
//!
//! The generator is SplitMix64 (G. Steele, D. Lea, C. Flood, Fast splittable
//! pseudorandom number generators, OOPSLA 2014).

use std::f64::consts::TAU;

#[derive(Clone, Debug)]
pub struct Random {
    state: u64,
}

const STEP: u64 = 0x9e37_79b9_7f4a_7c15;

fn mixed(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

impl Random {
    pub fn new(seed: u64) -> Random {
        Random { state: mixed(seed) }
    }

    /// Row `n` of the same seed: rows do not depend on each other, so parts
    /// of a run can be computed in any order.
    pub fn row(seed: u64, n: u64) -> Random {
        Random {
            state: mixed(seed ^ mixed(n.wrapping_mul(STEP).wrapping_add(1))),
        }
    }

    fn bits(&mut self) -> u64 {
        self.state = self.state.wrapping_add(STEP);
        mixed(self.state)
    }

    /// Evenly from 0 to 1, 1 left out.
    pub fn part(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Evenly from -1 to 1.
    pub fn either(&mut self) -> f64 {
        2.0 * self.part() - 1.0
    }

    /// Normally distributed about 0 with the deviation 1 (Box and Muller).
    pub fn normal(&mut self) -> f64 {
        let far = (-2.0 * (1.0 - self.part()).ln()).sqrt();
        far * (TAU * self.part()).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_are_even_and_repeat() {
        let mut r = Random::row(7, 3);
        let first: Vec<f64> = (0..20_000).map(|_| r.part()).collect();
        let mut again = Random::row(7, 3);
        assert!(first.iter().all(|v| *v == again.part()));
        let mean = first.iter().sum::<f64>() / first.len() as f64;
        // Four deviations of the mean of so many.
        assert!((mean - 0.5).abs() < 4.0 * 0.289 / 141.0, "{mean}");
        assert_ne!(Random::row(7, 4).part(), first[0]);
    }

    #[test]
    fn normal_numbers_have_deviation_one() {
        let mut r = Random::new(1);
        let n = 20_000;
        let square = (0..n).map(|_| r.normal().powi(2)).sum::<f64>() / f64::from(n);
        assert!((square - 1.0).abs() < 0.05, "{square}");
    }
}
