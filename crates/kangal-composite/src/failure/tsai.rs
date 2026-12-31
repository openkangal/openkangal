// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tsai-Hill and Tsai-Wu: one smooth surface for all stresses. The mode named
//! is that of the direction with the largest share.

use super::{largest, of_powers, Exposure};
use crate::material::Strength;

pub(super) fn hill(s: &Strength, stress: [f64; 3]) -> Exposure {
    let [s1, s2, s12] = stress;
    let x = if s1 >= 0.0 { s.pull1 } else { s.push1 };
    let y = if s2 >= 0.0 { s.pull2 } else { s.push2 };
    let sum = (s1 / x).powi(2) - s1 * s2 / (x * x) + (s2 / y).powi(2) + (s12 / s.shear12).powi(2);
    Exposure {
        value: sum.max(0.0).sqrt(),
        mode: largest::stress(s, stress).mode,
    }
}

pub(super) fn wu(s: &Strength, interaction: f64, stress: [f64; 3]) -> Exposure {
    let [s1, s2, s12] = stress;
    let f1 = 1.0 / s.pull1 - 1.0 / s.push1;
    let f2 = 1.0 / s.pull2 - 1.0 / s.push2;
    let f11 = 1.0 / (s.pull1 * s.push1);
    let f22 = 1.0 / (s.pull2 * s.push2);
    let f66 = 1.0 / (s.shear12 * s.shear12);
    let f12 = interaction * (f11 * f22).sqrt();
    let square = f11 * s1 * s1 + f22 * s2 * s2 + f66 * s12 * s12 + 2.0 * f12 * s1 * s2;
    Exposure {
        value: of_powers(square, f1 * s1 + f2 * s2),
        mode: largest::stress(s, stress).mode,
    }
}
