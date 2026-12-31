// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a crack holds: K against the toughness, and for a material that
//! yields before it breaks both together in a failure assessment diagram
//! (docs/design/cracks.md, "Diagram").
//!
//! The line is option 1 of BS 7910 for materials without a yield plateau, as
//! printed in the open Guidance Notes on Fracture Analysis for Marine and
//! Offshore Structures of the American Bureau of Shipping (2022), section 6,
//! 4.1.

use crate::error::CrackError;

/// MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    pub yields: f64,
    pub tensile: f64,
    pub young: f64,
}

/// What the material stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    /// MPa·√mm.
    pub toughness: f64,
    /// Without it only the toughness is looked at.
    pub strength: Option<Strength>,
}

/// A crack under its load in the diagram.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Judged {
    /// K over the toughness.
    pub toughness_used: f64,
    /// Reference stress over yield strength; 0 when that is not known.
    pub strength_used: f64,
    /// The factor on the load at which the line is reached; NaN when the load
    /// is none.
    pub safety: f64,
}

impl Judged {
    pub fn holds(&self) -> bool {
        self.safety > 1.0
    }

    /// Does collapse decide rather than toughness?
    pub fn collapses(&self, limit: &Limit) -> bool {
        let most = limit.strength.map(|s| s.most_used());
        most.is_some_and(|m| self.safety * self.strength_used >= m * (1.0 - 1e-6))
    }
}

/// Loads can grow without bound for a crack that carries nothing.
pub const SAFEST: f64 = 1e6;

impl Strength {
    /// Where the diagram ends: the mean of both strengths over the lower.
    pub fn most_used(&self) -> f64 {
        0.5 * (self.yields + self.tensile) / self.yields
    }

    /// The part of the toughness that can be used at `l` of the yield
    /// strength.
    pub fn line(&self, l: f64) -> f64 {
        let l = l.max(0.0);
        if l > self.most_used() {
            return 0.0;
        }
        let mu = (0.001 * self.young / self.yields).min(0.6);
        let rising = |l: f64| {
            let fall = 0.3 + 0.7 * (-mu * l.powi(6)).exp();
            fall / (1.0 + 0.5 * l * l).sqrt()
        };
        if l <= 1.0 {
            return rising(l);
        }
        let n = 0.3 * (1.0 - self.yields / self.tensile);
        rising(1.0) * l.powf((n - 1.0) / (2.0 * n))
    }
}

impl Limit {
    pub fn check(&self) -> Result<(), CrackError> {
        let sound = |v: f64| v.is_finite() && v > 0.0;
        if !sound(self.toughness) {
            return Err(CrackError::Input("the fracture toughness"));
        }
        match self.strength {
            Some(s) if !(sound(s.yields) && sound(s.young) && s.tensile > s.yields) => Err(
                CrackError::Input("the yield strength, which is below the tensile strength,"),
            ),
            _ => Ok(()),
        }
    }

    /// A crack with `k` (MPa·√mm) in a wall with the reference stress
    /// `reference` (MPa).
    pub fn judge(&self, k: f64, reference: f64) -> Judged {
        let toughness_used = kangal_field::largest([k]) / self.toughness;
        // Without a strength the reference stress says nothing.
        let lost = self.strength.is_some() && reference.is_nan();
        if toughness_used.is_nan() || lost {
            return Judged {
                toughness_used,
                strength_used: reference,
                safety: f64::NAN,
            };
        }
        let Some(s) = self.strength else {
            return Judged {
                toughness_used,
                strength_used: 0.0,
                safety: (1.0 / toughness_used).min(SAFEST),
            };
        };
        let strength_used = reference.max(0.0) / s.yields;
        let holds = |load: f64| {
            let l = load * strength_used;
            l < s.most_used() && load * toughness_used < s.line(l)
        };
        // The load grows along a straight line from the corner of the
        // diagram, which meets the falling line once.
        let mut low = 0.0;
        let mut high = SAFEST;
        if !holds(high) {
            for _ in 0..200 {
                let middle = if low > 0.0 {
                    (low * high).sqrt()
                } else {
                    high * 1e-3
                };
                match holds(middle) {
                    true => low = middle,
                    false => high = middle,
                }
                if high - low < 1e-12 * high {
                    break;
                }
            }
        }
        Judged {
            toughness_used,
            strength_used,
            safety: high,
        }
    }
}
