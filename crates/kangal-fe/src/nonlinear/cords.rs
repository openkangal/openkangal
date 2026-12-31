// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cords in rubber: they pull along one direction and never push (after
//! Holzapfel, Gasser and Ogden 2000). Design: `docs/design/nonlinear.md`,
//! "Rubber that softens, cords".

use super::rubber::{spread, Pulled};
use super::tensor::{column, det, inverse, M3};

/// Energy `stiffness / (2 growth) (exp(growth (I - 1)^2) - 1)` while `I`, the
/// square of the stretch along them with the change of volume taken out, is
/// above 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cords {
    /// MPa.
    pub stiffness: f64,
    /// 0: they do not get stiffer.
    pub growth: f64,
    /// Of the length 1, in the undeformed body.
    pub along: [f64; 3],
}

impl Cords {
    pub(super) fn is_usable(&self) -> bool {
        let length: f64 = self.along.iter().map(|v| v * v).sum();
        self.stiffness > 0.0
            && self.stiffness.is_finite()
            && self.growth >= 0.0
            && self.growth.is_finite()
            && (length - 1.0).abs() < 1e-9
    }

    /// Adds what they answer to `C`.
    pub(super) fn add(&self, c: &M3, out: &mut Pulled) {
        let a = self.along;
        let pair: M3 = std::array::from_fn(|i| std::array::from_fn(|j| a[i] * a[j]));
        let whole: f64 = (0..3)
            .map(|i| (0..3).map(|j| pair[i][j] * c[i][j]).sum::<f64>())
            .sum();
        let i3 = det(c);
        let part = i3.powf(-1.0 / 3.0);
        let over = part * whole - 1.0;
        if !(over > 0.0) {
            return;
        }
        let grown = (self.growth * over * over).exp();
        // The derivatives of the energy with the invariant.
        let first = self.stiffness * over * grown;
        let second = self.stiffness * (1.0 + 2.0 * self.growth * over * over) * grown;
        out.energy += match self.growth > 0.0 {
            true => 0.5 * self.stiffness / self.growth * (self.growth * over * over).exp_m1(),
            false => 0.5 * self.stiffness * over * over,
        };
        let back = inverse(c, i3);
        let around = spread(&back);
        let (own, back) = (column(&pair), column(&back));
        // The derivative of the invariant with C.
        let turns: [f64; 6] = std::array::from_fn(|k| part * (own[k] - whole / 3.0 * back[k]));
        for (r, row) in out.stiffness.iter_mut().enumerate() {
            out.stress[r] += 2.0 * first * turns[r];
            for (s, v) in row.iter_mut().enumerate() {
                let bends = part
                    * (whole / 9.0 * back[r] * back[s]
                        - (back[r] * own[s] + own[r] * back[s]) / 3.0
                        + whole / 3.0 * around[r][s]);
                *v += 4.0 * (first * bends + second * turns[r] * turns[s]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tensor::UNIT;
    use super::*;

    fn nothing() -> Pulled {
        Pulled {
            energy: 0.0,
            stress: [0.0; 6],
            stiffness: [[0.0; 6]; 6],
        }
    }

    #[test]
    fn cords_pull_and_never_push() {
        let cords = Cords {
            stiffness: 1.0,
            growth: 2.0,
            along: [1.0, 0.0, 0.0],
        };
        let force = |l: f64| {
            let c = [[l * l, 0.0, 0.0], [0.0, 1.0 / l, 0.0], [0.0, 0.0, 1.0 / l]];
            let mut out = nothing();
            cords.add(&c, &mut out);
            l * out.stress[0] - out.stress[1] / (l * l)
        };
        assert!((force(1.2) - 1.555_330_690).abs() < 1e-9, "{}", force(1.2));
        assert_eq!(force(0.9), 0.0);
        let mut out = nothing();
        cords.add(&UNIT, &mut out);
        assert_eq!(out.stress, [0.0; 6]);
    }
}
