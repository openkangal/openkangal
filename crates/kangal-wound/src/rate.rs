// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast resin cures, and the point below which it is a glass.

use crate::error::WoundError;

/// J/(mol K).
const GAS: f64 = 8.314;

/// The share cured, 0 to 1, by time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    /// `(k1 + k2 q^m) (1 - q)^n` with `k = A exp(-E / (R T))`: A in 1/s, E in J/mol.
    General {
        a: [f64; 2],
        e: [f64; 2],
        m: f64,
        n: f64,
    },
    /// The epoxy 3501-6, after W. I. Lee, A. C. Loos, G. S. Springer 1982.
    Epoxy3501,
}

impl Rate {
    pub fn check(&self) -> Result<(), WoundError> {
        let good = match self {
            Rate::General { a, e, m, n } => {
                a.iter().chain(e).all(|v| *v >= 0.0 && v.is_finite())
                    && a[0] + a[1] > 0.0
                    && *m >= 0.0
                    && *n > 0.0
            }
            Rate::Epoxy3501 => true,
        };
        match good {
            true => Ok(()),
            false => Err(WoundError::bad("the law of the cure cannot be used")),
        }
    }

    /// 1/s at `kelvin`.
    pub fn at(&self, q: f64, kelvin: f64) -> f64 {
        let q = q.clamp(0.0, 1.0);
        let k = |a: f64, e: f64| a * (-e / (GAS * kelvin)).exp();
        match self {
            Rate::General { a, e, m, n } => {
                (k(a[0], e[0]) + k(a[1], e[1]) * q.powf(*m)) * (1.0 - q).powf(*n)
            }
            // The constants are by the minute.
            Rate::Epoxy3501 if q <= 0.3 => {
                (k(2.101e9 / 60.0, 8.07e4) + k(-2.014e9 / 60.0, 7.78e4) * q)
                    * (1.0 - q)
                    * (0.47 - q)
            }
            Rate::Epoxy3501 => k(1.960e5 / 60.0, 5.66e4) * (1.0 - q),
        }
    }

    /// What is cured `seconds` later at an even temperature, by steps of at most a
    /// hundredth.
    pub fn after(&self, mut q: f64, kelvin: f64, seconds: f64) -> f64 {
        let mut left = seconds;
        while left > 0.0 && q < 1.0 {
            let fast = self.at(q, kelvin);
            let step = match fast > 0.0 {
                true => left.min(SMALL / fast),
                false => left,
            };
            let half = (q + 0.5 * step * fast).min(1.0);
            let next = q + step * self.at(half, kelvin).max(0.0);
            left -= step;
            if next <= q {
                break;
            }
            q = next.min(1.0);
        }
        q
    }
}

/// The most a step cures.
const SMALL: f64 = 0.01;

/// The glass point by how far it is cured (A. T. DiBenedetto), K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    pub raw: f64,
    pub cured: f64,
    /// From a test, 0 to 1.
    pub bend: f64,
}

impl Glass {
    pub fn at(&self, q: f64) -> f64 {
        let part = self.bend * q / (1.0 - (1.0 - self.bend) * q);
        self.raw + (self.cured - self.raw) * part
    }
}
