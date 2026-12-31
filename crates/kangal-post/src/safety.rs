// SPDX-License-Identifier: AGPL-3.0-or-later
//! Safety factors of a stress state for ductile and brittle materials.

use serde::{Deserialize, Serialize};

use crate::error::PostError;
use crate::field::Shear;
use crate::tensor::{principal, tresca, von_mises};

/// When a material fails. Strengths are positive, in the unit of the stress.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Criterion {
    /// Ductile: von Mises stress reaches the yield strength.
    VonMises { yield_strength: f64 },
    /// Ductile, on the safe side: Tresca stress reaches the yield strength.
    Tresca { yield_strength: f64 },
    /// Brittle: one principal stress reaches the tensile or the compressive
    /// strength.
    LargestNormal { tension: f64, compression: f64 },
    /// Brittle, on the safe side: tension and compression act together
    /// (Coulomb-Mohr).
    CoulombMohr { tension: f64, compression: f64 },
}

impl Criterion {
    pub(crate) fn check(&self) -> Result<(), PostError> {
        let strengths = match *self {
            Criterion::VonMises { yield_strength } | Criterion::Tresca { yield_strength } => {
                [yield_strength; 2]
            }
            Criterion::LargestNormal {
                tension,
                compression,
            }
            | Criterion::CoulombMohr {
                tension,
                compression,
            } => [tension, compression],
        };
        if strengths.iter().all(|s| s.is_finite() && *s > 0.0) {
            Ok(())
        } else {
            Err(PostError::Input("The strength must be greater than zero"))
        }
    }

    /// How much of the strength is used: 1 at failure.
    pub(crate) fn use_of(&self, stress: &[f64; 6]) -> f64 {
        let ends = || {
            let [first, _, third] = principal(stress, Shear::Tensor).values;
            (first.max(0.0), (-third).max(0.0))
        };
        match *self {
            Criterion::VonMises { yield_strength } => von_mises(stress) / yield_strength,
            Criterion::Tresca { yield_strength } => tresca(stress) / yield_strength,
            Criterion::LargestNormal {
                tension,
                compression,
            } => {
                let (pull, push) = ends();
                (pull / tension).max(push / compression)
            }
            Criterion::CoulombMohr {
                tension,
                compression,
            } => {
                let (pull, push) = ends();
                pull / tension + push / compression
            }
        }
    }
}

/// The factor by which a stress could grow until failure; None when it never
/// fails by this criterion.
pub fn safety_factor(stress: &[f64; 6], criterion: &Criterion) -> Result<Option<f64>, PostError> {
    criterion.check()?;
    if stress.iter().any(|s| !s.is_finite()) {
        return Err(PostError::Input("The stress is not a number"));
    }
    let used = criterion.use_of(stress);
    Ok((used > 0.0).then(|| 1.0 / used))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factor(stress: [f64; 6], criterion: Criterion) -> f64 {
        safety_factor(&stress, &criterion).unwrap().unwrap()
    }

    #[test]
    fn hand_calculated_factors() {
        let pull = [100.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let push = [-100.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let shear = [0.0, 0.0, 0.0, 0.0, 0.0, 100.0];
        let yield_strength = 250.0;
        assert!((factor(pull, Criterion::VonMises { yield_strength }) - 2.5).abs() < 1e-12);
        assert!((factor(shear, Criterion::Tresca { yield_strength }) - 1.25).abs() < 1e-12);
        let by_mises = factor(shear, Criterion::VonMises { yield_strength });
        assert!((by_mises - 2.5 / 3f64.sqrt()).abs() < 1e-12);

        let (tension, compression) = (200.0, 800.0);
        let normal = Criterion::LargestNormal {
            tension,
            compression,
        };
        let mohr = Criterion::CoulombMohr {
            tension,
            compression,
        };
        for criterion in [normal, mohr] {
            assert!((factor(pull, criterion) - 2.0).abs() < 1e-12);
            assert!((factor(push, criterion) - 8.0).abs() < 1e-12);
        }
        assert!((factor(shear, normal) - 2.0).abs() < 1e-12);
        // 1/n = 100/200 + 100/800.
        assert!((factor(shear, mohr) - 1.6).abs() < 1e-12);
    }

    #[test]
    fn no_stress_never_fails_and_no_strength_is_refused() {
        let criterion = Criterion::VonMises {
            yield_strength: 250.0,
        };
        assert_eq!(safety_factor(&[0.0; 6], &criterion), Ok(None));
        let missing = Criterion::VonMises {
            yield_strength: 0.0,
        };
        assert!(safety_factor(&[0.0; 6], &missing).is_err());
        assert!(safety_factor(&[f64::NAN; 6], &criterion).is_err());
    }
}
