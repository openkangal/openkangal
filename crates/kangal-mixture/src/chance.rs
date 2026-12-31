// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers by chance that are the same for the same seed on every computer
//! (Steele, Lea and Flood 2014, "Fast splittable pseudorandom number
//! generators").

pub(crate) struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From 0 up to 1.
    pub fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Normally spread round 0 with the variance 1 (Box and Muller 1958).
    pub fn normal(&mut self) -> f64 {
        let far = (-2.0 * (1.0 - self.part()).ln()).sqrt();
        far * (std::f64::consts::TAU * self.part()).cos()
    }
}
