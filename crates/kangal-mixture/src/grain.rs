// SPDX-License-Identifier: AGPL-3.0-or-later
//! A metal of many crystals that lie every way: between even stress in all
//! grains and even strain (Voigt, Reuss; their mean after Hill 1952).

use crate::stuff::{parts, Constants};
use crate::tensor::inverse;

/// Bulk and shear stiffness, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grains {
    /// Every grain with the same stress: the least there can be.
    pub least: [f64; 2],
    /// Every grain with the same strain: the most there can be.
    pub most: [f64; 2],
}

/// `E` and Poisson's ratio of bulk and shear stiffness.
fn plain([k, g]: [f64; 2]) -> [f64; 2] {
    [
        9.0 * k * g / (3.0 * k + g),
        (3.0 * k - 2.0 * g) / (6.0 * k + 2.0 * g),
    ]
}

impl Grains {
    /// Young's modulus and Poisson's ratio: at the lower bound, at the mean of
    /// both, and at the upper one.
    pub fn constants(&self) -> [[f64; 2]; 3] {
        let middle = [0, 1].map(|i| 0.5 * (self.least[i] + self.most[i]));
        [self.least, middle, self.most].map(plain)
    }
}

/// Grains of a crystal with these constants along its axes. None: no body has
/// them.
pub fn grains(crystal: &Constants) -> Option<Grains> {
    let c = crystal.stiffness()?;
    // The mean of the inverse over all directions is made of its parts too.
    let [bulk, shear] = parts(&inverse(&c)?);
    Some(Grains {
        // Of a soft one `K` is 1/9K and `G` 1/4G.
        least: [1.0 / (9.0 * bulk), 1.0 / (4.0 * shear)],
        most: parts(&c),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inclusion::tests::near;

    /// A cubic crystal of 170, 120 and 75 GPa: K = (c11 + 2 c12) / 3, even
    /// strain G = (c11 - c12 + 3 c44) / 5, even stress
    /// 5 (c11 - c12) c44 / (4 c44 + 3 (c11 - c12)).
    #[test]
    fn a_cubic_crystal() {
        let (a, b) = (170.0, 120.0);
        let young = (a - b) * (a + 2.0 * b) / (a + b);
        let crystal = Constants {
            young: [young; 3],
            poisson: [b / (a + b); 3],
            shear: [75.0; 3],
        };
        let own = grains(&crystal).unwrap();
        near(own.least[0], 410.0 / 3.0, 1e-12);
        near(own.most[0], 410.0 / 3.0, 1e-12);
        near(own.most[1], 55.0, 1e-12);
        near(own.least[1], 41.666_666_67, 1e-9);
        let [low, middle, high] = own.constants();
        assert!(low[0] < middle[0] && middle[0] < high[0]);
        // Without directions both bounds are the crystal itself.
        let even = grains(&Constants::even(210.0, 0.3)).unwrap();
        near(even.least[1], even.most[1], 1e-12);
    }
}
