// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers that look like chance but are the same in every run.
//! G. L. Steele, D. Lea, C. H. Flood, Fast splittable pseudorandom number
//! generators, OOPSLA 2014.

use glam::{DQuat, DVec3};
use std::f64::consts::TAU;

#[derive(Clone, Debug)]
pub(crate) struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// From 0 up to 1, without 1.
    pub fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.part()
    }

    /// Any way a body can be turned, all alike likely.
    /// K. Shoemake, Uniform random rotations, Graphics Gems III (1992).
    pub fn turn(&mut self) -> DQuat {
        let (a, b, c) = (self.part(), TAU * self.part(), TAU * self.part());
        let (u, v) = ((1.0 - a).sqrt(), a.sqrt());
        DQuat::from_xyzw(u * b.sin(), u * b.cos(), v * c.sin(), v * c.cos()).normalize()
    }

    /// A point of the box from -1 to 1.
    pub fn shift(&mut self) -> DVec3 {
        DVec3::new(
            self.between(-1.0, 1.0),
            self.between(-1.0, 1.0),
            self.between(-1.0, 1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_is_even_and_the_same_every_time() {
        let mut a = Chance::new(7);
        let mut b = Chance::new(7);
        let mut sum = 0.0;
        for _ in 0..10_000 {
            let v = a.part();
            assert_eq!(v, b.part());
            assert!((0.0..1.0).contains(&v));
            sum += v;
        }
        assert!((sum / 10_000.0 - 0.5).abs() < 0.01);
        // Turned axes point everywhere: their mean is nothing.
        let mut mean = DVec3::ZERO;
        for _ in 0..10_000 {
            mean += a.turn() * DVec3::X / 10_000.0;
        }
        assert!(mean.length() < 0.03);
    }
}
