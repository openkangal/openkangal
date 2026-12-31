// SPDX-License-Identifier: AGPL-3.0-or-later
//! The index over wavelength and temperature.

use super::{LINE_C, LINE_D, LINE_F};

/// How the index goes with the wavelength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dispersion {
    Constant(f64),
    /// n² = 1 + Σ B·λ²/(λ² − C), λ in µm, C in µm² (W. Sellmeier 1871).
    Sellmeier(&'static [[f64; 2]]),
    /// Known are only the index at the line d and the Abbe number: between
    /// them n = A + B/λ² (A. Cauchy; E. Hecht, Optics, 3.5.1). A few units of
    /// the fourth decimal off for real glasses in visible light.
    Numbers {
        index: f64,
        abbe: f64,
    },
}

/// nm² in µm².
fn square(nm: f64) -> f64 {
    (nm * 1e-3).powi(2)
}

impl Dispersion {
    /// `None` where the formula has no value.
    pub fn index(&self, nm: f64) -> Option<f64> {
        let l2 = square(nm);
        let n = match *self {
            Dispersion::Constant(n) => n,
            Dispersion::Sellmeier(terms) => {
                let sum: f64 = terms.iter().map(|[b, c]| b * l2 / (l2 - c)).sum();
                (1.0 + sum).sqrt()
            }
            Dispersion::Numbers { index, abbe } => {
                let spread = (index - 1.0) / abbe;
                let b = spread / (1.0 / square(LINE_F) - 1.0 / square(LINE_C));
                index + b * (1.0 / l2 - 1.0 / square(LINE_D))
            }
        };
        (n.is_finite() && n > 0.0).then_some(n)
    }
}

/// How the index goes with the temperature, the air staying as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heat {
    /// Not known: the index stays.
    Unknown,
    /// So much for each degree.
    Even(f64),
    /// The six numbers D0, D1, D2, E0, E1 and λ_TK of the formula makers of
    /// optical glass publish: Δn = (n² − 1)/(2n)·(D0·T + D1·T² + D2·T³ +
    /// (E0·T + E1·T²)/(λ² − λ_TK²)), T from 20 °C on, λ in µm.
    Formula([f64; 6]),
}

impl Heat {
    /// The change of the index `n` at 20 °C when `t` degrees warmer.
    pub(super) fn change(&self, nm: f64, n: f64, t: f64) -> f64 {
        match *self {
            Heat::Unknown => 0.0,
            Heat::Even(each) => each * t,
            Heat::Formula([d0, d1, d2, e0, e1, tk]) => {
                let near = (e0 * t + e1 * t * t) / (square(nm) - tk * tk);
                let sum = d0 * t + d1 * t * t + d2 * t.powi(3) + near;
                (n * n - 1.0) / (2.0 * n) * sum
            }
        }
    }
}
