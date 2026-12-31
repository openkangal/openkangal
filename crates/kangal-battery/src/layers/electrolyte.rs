// SPDX-License-Identifier: AGPL-3.0-or-later
//! The salt through negative electrode, separator and positive electrode.

use super::{salt_conducts, salt_diffusion, three, Layers, FARADAY};

/// Slices of each layer.
const SLICES: usize = 16;
/// The way through pores is longer: conductivities times the pores to this.
const WINDING: f64 = 1.5;

#[derive(Clone, Debug)]
pub(super) struct Electrolyte {
    /// Thickness and pores of the three layers.
    layers: [[f64; 2]; 3],
    /// mol/m³.
    salt: Vec<f64>,
    /// The part of the salt that the reactions move, of each A.
    moved: f64,
}

impl Electrolyte {
    pub fn even(l: &Layers) -> Electrolyte {
        Electrolyte {
            layers: [
                [l.negative.thickness, l.negative.pores],
                l.separator,
                [l.positive.thickness, l.positive.pores],
            ],
            salt: vec![l.salt; 3 * SLICES],
            moved: (1.0 - l.transference) / FARADAY,
        }
    }

    fn width(&self, k: usize) -> f64 {
        self.layers[k / SLICES][0] / SLICES as f64
    }

    /// `current`: A/m², positive in discharge.
    pub fn pass(&mut self, current: f64, step: f64) {
        let n = self.salt.len();
        let mut low = vec![0.0; n];
        let mut high = vec![0.0; n];
        let mut mid = vec![1.0; n];
        let half = |k: usize| {
            let pores = self.layers[k / SLICES][1];
            0.5 * self.width(k) / (salt_diffusion(self.salt[k]).max(1e-13) * pores.powf(WINDING))
        };
        for k in 0..n {
            let over = step / (self.width(k) * self.layers[k / SLICES][1]);
            if k > 0 {
                low[k] = -over / (half(k - 1) + half(k));
            }
            if k + 1 < n {
                high[k] = -over / (half(k) + half(k + 1));
            }
            mid[k] -= low[k] + high[k];
        }
        let mut right = self.salt.clone();
        for (k, c) in right.iter_mut().enumerate() {
            let [thick, pores] = self.layers[k / SLICES];
            let made = self.moved * current / thick;
            *c += step / pores
                * match k / SLICES {
                    0 => made,
                    1 => 0.0,
                    _ => -made,
                };
        }
        three(&low, &mut mid, &high, &mut right);
        self.salt = right;
    }

    fn mean(&self, layer: usize, of: impl Fn(f64) -> f64) -> f64 {
        let own = &self.salt[layer * SLICES..(layer + 1) * SLICES];
        own.iter().map(|c| of(*c)).sum::<f64>() / SLICES as f64
    }

    pub fn least(&self) -> f64 {
        self.salt.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// The mean of the root of the salt in an electrode (0: the negative).
    pub fn root(&self, positive: bool) -> f64 {
        self.mean(2 * usize::from(positive), |c| c.max(0.0).sqrt())
    }

    /// The mean logarithm in the positive less that in the negative.
    pub fn logarithm(&self) -> f64 {
        let of = |layer| self.mean(layer, |c| c.max(1e-3).ln());
        of(2) - of(0)
    }

    /// ohm m² between the middles of the reactions: they are even over the
    /// electrodes, which leaves a third of their thickness.
    pub fn resistance(&self) -> f64 {
        let of = |layer: usize| {
            let [thick, pores] = self.layers[layer];
            thick / (salt_conducts(self.mean(layer, |c| c)).max(1e-3) * pores.powf(WINDING))
        };
        of(0) / 3.0 + of(1) + of(2) / 3.0
    }

    /// How much higher the electrolyte is at the separator than in the mean
    /// of the negative electrode, V; `current` in A/m², `thermal` = R T / F.
    pub fn rise_at_separator(&self, current: f64, thermal: f64, transference: f64) -> f64 {
        let [thick, pores] = self.layers[0];
        let mean = self.mean(0, |c| c);
        let conducts = salt_conducts(mean).max(1e-3) * pores.powf(WINDING);
        let there = self.salt[SLICES - 1].max(1e-3).ln();
        let salt = 2.0 * thermal * (1.0 - transference);
        salt * (there - self.mean(0, |c| c.max(1e-3).ln())) - current * thick / (3.0 * conducts)
    }

    #[cfg(test)]
    fn all(&self) -> f64 {
        let own = |(k, c): (usize, &f64)| c * self.width(k) * self.layers[k / SLICES][1];
        self.salt.iter().enumerate().map(own).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settled: across the separator the salt falls by `(1 - t) i L / (F D)`.
    #[test]
    fn the_salt_settles_and_none_is_lost() {
        let l = Layers::published();
        let mut e = Electrolyte::even(&l);
        let before = e.all();
        for _ in 0..3000 {
            e.pass(10.0, 1.0);
        }
        assert!((e.all() / before - 1.0).abs() < 1e-10);
        let [a, b] = [e.salt[SLICES], e.salt[2 * SLICES - 1]];
        let middle = salt_diffusion(0.5 * (a + b)) * 0.47f64.powf(1.5);
        let wide = 12e-6 * (SLICES - 1) as f64 / SLICES as f64;
        let falls = (1.0 - 0.2594) * 10.0 * wide / (FARADAY * middle);
        assert!(((a - b) / falls - 1.0).abs() < 0.01, "{} {falls}", a - b);
    }
}
