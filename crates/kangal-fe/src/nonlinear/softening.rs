// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rubber that is softer after its first pull (Ogden and Roxburgh 1999): below
//! the largest energy it has held its stress is a part of its own. Design:
//! `docs/design/nonlinear.md`, "Rubber that softens, cords".

use super::rubber::Pulled;

/// The stress is `1 - erf((Wm - W) / (energy + share Wm)) / ratio` of its own
/// where the energy W of the shape is below its largest value Wm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Softening {
    /// Above 1; the stress never falls below `1 - 1 / ratio` of its own.
    pub ratio: f64,
    /// MPa.
    pub energy: f64,
    /// 0: the first form of the law.
    pub share: f64,
}

/// `2 / sqrt(pi)`.
const FRAC: f64 = std::f64::consts::FRAC_2_SQRT_PI;

/// The error function from 0 on, as a sum without differences.
fn erf(x: f64) -> f64 {
    if x > 6.0 {
        return 1.0;
    }
    let (mut term, mut sum, mut n) = (x, x, 0.0);
    while term > 1e-17 * sum {
        n += 1.0;
        term *= 2.0 * x * x / (2.0 * n + 1.0);
        sum += term;
    }
    FRAC * (-x * x).exp() * sum
}

/// The integral of the error function from 0 on, plus `1 / sqrt(pi)`.
fn erf_sum(x: f64) -> f64 {
    x * erf(x) + 0.5 * FRAC * (-x * x).exp()
}

impl Softening {
    pub(super) fn is_usable(&self) -> bool {
        self.ratio > 1.0
            && self.ratio.is_finite()
            && self.energy > 0.0
            && self.energy.is_finite()
            && self.share >= 0.0
            && self.share.is_finite()
    }

    /// The energy over which it softens after `most`.
    fn width(&self, most: f64) -> f64 {
        self.energy + self.share * most
    }

    /// What a pull up to the energy `most` turned to heat, seen when it is let
    /// go.
    fn lost(&self, most: f64) -> f64 {
        let width = self.width(most);
        width / self.ratio * (erf_sum(most / width) - erf_sum(0.0))
    }

    /// Makes `own` that of a point whose largest energy so far was `before`;
    /// the largest one now, and the heat of the step.
    pub(super) fn soften(&self, own: &mut Pulled, before: f64) -> [f64; 2] {
        let energy = own.energy;
        if !(energy < before) {
            own.energy = energy - self.lost(energy);
            return [energy, self.lost(energy) - self.lost(before)];
        }
        let width = self.width(before);
        let below = (before - energy) / width;
        let part = 1.0 - erf(below) / self.ratio;
        let turns = FRAC / (self.ratio * width) * (-below * below).exp();
        for (row, r) in own.stiffness.iter_mut().zip(own.stress) {
            for (v, s) in row.iter_mut().zip(own.stress) {
                *v = part * *v + turns * r * s;
            }
        }
        own.stress.iter_mut().for_each(|s| *s *= part);
        own.energy = energy - width / self.ratio * (erf_sum(before / width) - erf_sum(below));
        [before, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nonlinear::plastic::Memory;
    use crate::nonlinear::rubber::Rubber;
    use crate::nonlinear::tensor::{M3, V6};

    fn close(got: f64, want: f64, off: f64) {
        assert!((got - want).abs() <= off, "{got} is not {want}");
    }

    #[test]
    fn the_error_function_is_that_of_the_tables() {
        close(erf(0.5), 0.520_499_877_813, 1e-12);
        close(erf(1.0), 0.842_700_792_950, 1e-12);
        close(erf(3.0), 0.999_977_909_503, 1e-12);
        assert_eq!((erf(0.0), erf(9.0)), (0.0, 1.0));
    }

    fn soft() -> Rubber {
        Rubber {
            softens: Some(Softening {
                ratio: 2.0,
                energy: 0.6,
                share: 0.0,
            }),
            ..Rubber::mooney(0.5, 0.0)
        }
    }

    /// `C` of a bar stretched to `l`, its volume kept.
    fn pulled(l: f64) -> M3 {
        [[l * l, 0.0, 0.0], [0.0, 1.0 / l, 0.0], [0.0, 0.0, 1.0 / l]]
    }

    /// The force of the bar over its first area: the pressure that leaves its
    /// sides free taken off.
    fn force(l: f64, stress: &V6) -> f64 {
        l * stress[0] - stress[1] / (l * l)
    }

    /// Neo-Hooke, c10 0.5, pulled to twice its length and let go.
    #[test]
    fn rubber_comes_back_softer() {
        let law = soft();
        let (up, _) = law.remembered(&pulled(1.5), false, &Memory::default());
        close(force(1.5, &up.stress), 1.055_555_556, 1e-9);
        let (far, memory) = law.remembered(&pulled(2.0), false, &Memory::default());
        close(memory.stress, 1.0, 1e-12);
        close(memory.work, 0.332_055_866, 1e-9);
        close(far.energy + memory.work, 1.0, 1e-12);
        let (back, after) = law.remembered(&pulled(1.5), false, &memory);
        close(force(1.5, &back.stress), 0.577_920_314, 1e-9);
        close(
            force(1.5, &back.stress) / force(1.5, &up.stress),
            0.547_503_455,
            1e-9,
        );
        assert_eq!((after.stress, after.work), (memory.stress, memory.work));
        // At rest nothing is held any more.
        let rest = law.remembered(&pulled(1.0), false, &memory).0;
        close(rest.energy, 0.0, 1e-12);
    }

    /// The stiffness against differences, softened and with cords.
    #[test]
    fn the_stiffness_is_the_change_of_the_stress() {
        let cords = crate::nonlinear::Cords {
            stiffness: 1.0,
            growth: 2.0,
            along: [2.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0],
        };
        let law = Rubber {
            cords: vec![cords],
            ..soft()
        };
        let memory = Memory {
            stress: 0.5,
            ..Memory::default()
        };
        let strain = [0.3, -0.1, 0.05, 0.1, 0.2, -0.15];
        let c = |v: &V6| -> M3 {
            [
                [1.0 + 2.0 * v[0], v[5], v[4]],
                [v[5], 1.0 + 2.0 * v[1], v[3]],
                [v[4], v[3], 1.0 + 2.0 * v[2]],
            ]
        };
        let own = law.remembered(&c(&strain), true, &memory).0;
        assert!(own.energy > 0.0);
        const STEP: f64 = 1e-6;
        for j in 0..6 {
            let at = |by: f64| {
                let mut v = strain;
                v[j] += by;
                law.remembered(&c(&v), true, &memory).0
            };
            let (ahead, behind) = (at(STEP), at(-STEP));
            let force = (ahead.energy - behind.energy) / (2.0 * STEP);
            close(force, own.stress[j], 1e-7);
            for i in 0..6 {
                let slope = (ahead.stress[i] - behind.stress[i]) / (2.0 * STEP);
                close(slope, own.stiffness[i][j], 1e-6);
            }
        }
    }
}
