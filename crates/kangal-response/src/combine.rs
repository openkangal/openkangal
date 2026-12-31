// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the largest values of the modes make one: they do not come at the
//! same time.

use crate::{Modes, Symmetric};

/// Rules for the modes of one direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Combination {
    /// The root of the sum of the squares: good when the frequencies stand
    /// well apart.
    Srss,
    /// The complete quadratic combination of Der Kiureghian: modes with
    /// neighbouring frequencies move together, as much as their damping lets
    /// them. Good in all cases.
    #[default]
    Cqc,
    /// The squares, and the products of every two modes whose frequencies are
    /// within 10 % of each other, without their signs.
    TenPercent,
    /// Everything at the same time: never too low, mostly far too high.
    Sum,
}

/// Rules for the directions of the shaking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Directions {
    /// The root of the sum of the squares.
    #[default]
    Srss,
    /// All of one direction and this part of the others, whichever is worst;
    /// 0.3 is usual.
    Part(f64),
}

/// How much two modes with these frequencies and damping ratios move
/// together under a broad shaking: 1 for twins, near 0 for modes well apart.
/// A. Der Kiureghian, Earthquake Engineering and Structural Dynamics 9 (1981).
pub fn correlation([f1, z1]: [f64; 2], [f2, z2]: [f64; 2]) -> f64 {
    let r = f2 / f1;
    let above = 8.0 * (z1 * z2).sqrt() * (z1 + r * z2) * r.powf(1.5);
    let below = (1.0 - r * r).powi(2)
        + 4.0 * z1 * z2 * r * (1.0 + r * r)
        + 4.0 * (z1 * z1 + z2 * z2) * r * r;
    if below > 0.0 {
        above / below
    } else {
        // Two undamped modes of one frequency.
        1.0
    }
}

impl Combination {
    /// The weights of the products of two modes.
    pub(crate) fn matrix(self, modes: &Modes) -> Symmetric {
        let own = |k: usize| [modes.frequency(k), modes.ratio(k)];
        Symmetric::from_fn(modes.len(), |i, j| match self {
            _ if i == j => 1.0,
            Combination::Srss => 0.0,
            Combination::Sum => 1.0,
            Combination::Cqc => correlation(own(i), own(j)),
            Combination::TenPercent => {
                let (a, b) = (own(i)[0], own(j)[0]);
                f64::from(u8::from((a - b).abs() <= 0.1 * a.min(b)))
            }
        })
    }
}

impl Directions {
    /// One value from those of the directions.
    pub(crate) fn together(self, values: &[f64]) -> f64 {
        match self {
            Directions::Srss => values.iter().map(|v| v * v).sum::<f64>().sqrt(),
            Directions::Part(part) => {
                let sum: f64 = values.iter().sum();
                let led_by = |v: &f64| v + part * (sum - v);
                values.iter().map(led_by).fold(0.0, kangal_field::larger)
            }
        }
    }
}
