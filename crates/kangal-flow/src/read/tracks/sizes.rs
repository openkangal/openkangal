// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains of many sizes (P. Rosin, E. Rammler, The laws governing the fineness
//! of powdered coal, Journal of the Institute of Fuel 7, 1933).

use super::eddies::Chance;

/// Of the mass, `exp(-(d / middle)^evenness)` is of grains larger than `d`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    /// 36.8 % of the mass is coarser; in the unit the sizes are wanted in.
    pub middle: f64,
    /// The larger, the more alike; 1 to 4 for what is milled or sprayed.
    pub evenness: f64,
    /// None is smaller or larger.
    pub least: f64,
    pub most: f64,
}

impl Sizes {
    fn law(&self, size: f64) -> f64 {
        (-(size / self.middle).powf(self.evenness)).exp()
    }

    /// The part of the mass that is coarser than `size`.
    pub fn above(&self, size: f64) -> f64 {
        let [all, none] = [self.least, self.most].map(|d| self.law(d));
        match size {
            d if d <= self.least => 1.0,
            d if d >= self.most => 0.0,
            d => (self.law(d) - none) / (all - none),
        }
    }

    /// `count` sizes that stand for the same mass each, in an order that has
    /// nothing to do with where the grains start.
    pub fn of(&self, count: usize, seed: u64) -> Vec<f64> {
        let [all, none] = [self.least, self.most].map(|d| self.law(d));
        let size = |k: usize| {
            let coarser = none + (all - none) * (k as f64 + 0.5) / count as f64;
            let d = self.middle * (-coarser.ln()).powf(1.0 / self.evenness);
            d.clamp(self.least, self.most)
        };
        let mut order: Vec<(u64, usize)> = (0..count)
            .map(|k| (Chance::of(!seed, k as u64).next(), k))
            .collect();
        order.sort_unstable();
        order.into_iter().map(|(_, k)| size(k)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_above_a_size_is_that_of_the_law() {
        let sizes = Sizes {
            middle: 50.0,
            evenness: 2.0,
            least: 1e-6,
            most: 1e6,
        };
        assert!((sizes.above(50.0) - (-1f64).exp()).abs() < 1e-9);
        assert!((sizes.above(100.0) - (-4f64).exp()).abs() < 1e-9);
        let all = sizes.of(10_000, 3);
        for d in [10.0, 30.0, 50.0, 80.0, 120.0] {
            let coarser = all.iter().filter(|a| **a > d).count() as f64 / 1e4;
            assert!((coarser - sizes.above(d)).abs() < 2e-4, "{d}: {coarser}");
        }
        // Neither the first nor the last ones are the coarse ones.
        let early = all[..5000].iter().sum::<f64>() / all[5000..].iter().sum::<f64>();
        assert!((early - 1.0).abs() < 0.05, "{early}");
    }

    #[test]
    fn cut_off_at_both_ends() {
        let sizes = Sizes {
            middle: 50.0,
            evenness: 1.5,
            least: 20.0,
            most: 90.0,
        };
        let all = sizes.of(500, 3);
        assert!(all.iter().all(|d| (20.0..=90.0).contains(d)));
        let coarser = all.iter().filter(|a| **a > 60.0).count() as f64 / 500.0;
        assert!((coarser - sizes.above(60.0)).abs() < 5e-3);
        assert_eq!([sizes.above(10.0), sizes.above(95.0)], [1.0, 0.0]);
    }
}
