// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers without a pattern, the same on every computer (SplitMix64,
//! Steele, Lea and Flood 2014).

#[derive(Clone, Debug)]
pub(crate) struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From 0 to 1, without 1.
    pub fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From −1 to 1.
    pub fn sway(&mut self) -> f64 {
        2.0 * self.part() - 1.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.part() * n as f64) as usize
    }

    /// Of a normal distribution with mean 0 and spread 1 (Box and Muller
    /// 1958).
    pub fn normal(&mut self) -> f64 {
        let far = (-2.0 * (1.0 - self.part()).ln()).sqrt();
        far * (2.0 * std::f64::consts::PI * self.part()).cos()
    }
}
