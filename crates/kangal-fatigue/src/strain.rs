// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strain life: the stress and strain at a notch from the elastic stress
//! (Neuber), life from the strain amplitude (Coffin and Manson)
//! (docs/design/fatigue.md, "Strain life").

use crate::error::{positive, FatigueError};
use kangal_matdata::{Material, Property, Quality};

/// How the mean stress of a closed loop counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrainMean {
    None,
    /// The mean stress lowers the fatigue strength (Morrow).
    Morrow,
    /// By the largest stress times the strain amplitude (Smith, Watson and
    /// Topper).
    #[default]
    SmithWatsonTopper,
}

/// Values of the strain life and of the cyclic stress-strain curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrainLife {
    /// Young's modulus, MPa.
    pub young: f64,
    /// Fatigue strength coefficient, MPa, and its exponent (negative).
    pub strength: f64,
    pub strength_exponent: f64,
    /// Fatigue ductility coefficient and its exponent (negative).
    pub ductility: f64,
    pub ductility_exponent: f64,
    /// Cyclic strength coefficient K', MPa, and its exponent n'.
    pub cyclic_strength: f64,
    pub cyclic_exponent: f64,
    /// Lowers the elastic part at a million cycles: surface and the like
    /// ([`crate::Factors::total`]).
    pub factor: f64,
    pub mean: StrainMean,
    /// The damage sum at which the part fails; 1 after Miner.
    pub damage_limit: f64,
    /// Made from the tensile strength, not from tests.
    pub estimated: bool,
}

/// A point on the stress-strain path of the material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub stress: f64,
    pub strain: f64,
}

/// More cycles than this count as endless.
const ENDLESS: f64 = 1e12;

/// The reversals at which [`StrainLife::factor`] acts in full.
const REVERSALS: f64 = 2e6;

impl StrainLife {
    /// The strain life of `material` at `t` kelvin. Without a cyclic curve of
    /// its own the one its strain life implies counts.
    pub fn of(material: &Material, t: f64) -> Result<StrainLife, FatigueError> {
        let life = material.strain_life_at(t)?;
        let cyclic = material.cyclic_curve_at(t)?;
        Ok(StrainLife {
            young: material.isotropic_at(t)?.0,
            strength: life.strength,
            strength_exponent: life.strength_exponent,
            ductility: life.ductility,
            ductility_exponent: life.ductility_exponent,
            cyclic_strength: cyclic.strength,
            cyclic_exponent: cyclic.exponent,
            factor: 1.0,
            mean: StrainMean::default(),
            damage_limit: 1.0,
            estimated: material.quality(Property::StrainLife) == Some(Quality::Estimated),
        })
    }

    pub(crate) fn check(&self) -> Result<(), FatigueError> {
        for (v, what) in [
            (self.young, "Young's modulus"),
            (self.strength, "the fatigue strength coefficient"),
            (self.ductility, "the fatigue ductility coefficient"),
            (self.cyclic_strength, "the cyclic strength coefficient"),
            (self.cyclic_exponent, "the cyclic hardening exponent"),
            (
                -self.strength_exponent,
                "a negative fatigue strength exponent",
            ),
            (
                -self.ductility_exponent,
                "a negative fatigue ductility exponent",
            ),
            (self.factor, "the factor of the surface"),
            (self.damage_limit, "the damage sum at failure"),
        ] {
            positive(v, what)?;
        }
        if self.cyclic_exponent > 1.0 {
            return Err(FatigueError::BadInput(
                "a cyclic hardening exponent up to 1",
            ));
        }
        if self.elastic_exponent() >= 0.0 {
            return Err(FatigueError::BadInput("the factor of the surface"));
        }
        Ok(())
    }

    fn elastic_exponent(&self) -> f64 {
        self.strength_exponent + self.factor.ln() / REVERSALS.ln()
    }

    /// The strain of a stress on the cyclic curve.
    pub fn strain(&self, stress: f64) -> f64 {
        let s = stress.abs();
        let e = s / self.young + (s / self.cyclic_strength).powf(1.0 / self.cyclic_exponent);
        e.copysign(stress)
    }

    /// The local stress and strain where the elastic stress would be
    /// `elastic`: stress times strain stay the same (Neuber).
    pub fn neuber(&self, elastic: f64) -> Local {
        let stress = self.neuber_stress(elastic.abs()).copysign(elastic);
        Local {
            stress,
            strain: self.strain(stress),
        }
    }

    /// Solves `s strain(s) = elastic² / E`. The left side is convex and the
    /// elastic stress lies above the root, so Newton's steps come down to it.
    fn neuber_stress(&self, elastic: f64) -> f64 {
        let (e, k, power) = (self.young, self.cyclic_strength, 1.0 / self.cyclic_exponent);
        if elastic == 0.0 {
            return 0.0;
        }
        let target = elastic * elastic / e;
        let mut s = elastic;
        for _ in 0..100 {
            let plastic = (s / k).powf(power);
            let off = s * (s / e + plastic) - target;
            let step = off / (2.0 * s / e + (power + 1.0) * plastic);
            s -= step;
            if step.abs() <= 1e-13 * s {
                break;
            }
        }
        s
    }

    /// The next point of the path: from `tip` along a branch of twice the
    /// cyclic curve (Masing), or from rest.
    pub(crate) fn reach(&self, elastic: f64, tip: Option<(f64, Local)>) -> Local {
        let Some((from, at)) = tip else {
            return self.neuber(elastic);
        };
        let half = self.neuber(0.5 * (elastic - from));
        Local {
            stress: at.stress + 2.0 * half.stress,
            strain: at.strain + 2.0 * half.strain,
        }
    }

    /// Cycles to failure of a closed loop between two points; 0 when its mean
    /// stress alone breaks the part.
    pub fn cycles(&self, a: Local, b: Local) -> f64 {
        let amplitude = 0.5 * (a.strain - b.strain).abs();
        let mean = 0.5 * (a.stress + b.stress);
        let max = a.stress.max(b.stress);
        let (sf, eb) = (self.strength, self.elastic_exponent());
        let (ef, c, e) = (self.ductility, self.ductility_exponent, self.young);
        let reversals = match self.mean {
            StrainMean::None => solve(amplitude, (sf / e, eb), (ef, c)),
            StrainMean::Morrow if mean >= sf => 0.0,
            StrainMean::Morrow => solve(amplitude, ((sf - mean) / e, eb), (ef, c)),
            StrainMean::SmithWatsonTopper => solve(
                max.max(0.0) * amplitude,
                (sf * sf / e, 2.0 * eb),
                (sf * ef, eb + c),
            ),
        };
        let cycles = 0.5 * reversals;
        if cycles > ENDLESS {
            f64::INFINITY
        } else {
            cycles
        }
    }
}

/// The `r` with `first.0 r^first.1 + second.0 r^second.1 = value`. In ln r the
/// left side falls and is convex; the larger root of one term alone lies
/// before the answer, so Newton's steps go up to it.
fn solve(value: f64, first: (f64, f64), second: (f64, f64)) -> f64 {
    if value <= 0.0 {
        return f64::INFINITY;
    }
    let alone = |t: (f64, f64)| (value / t.0).ln() / t.1;
    let mut x = alone(first).max(alone(second));
    for _ in 0..100 {
        let (p, q) = (
            first.0 * (first.1 * x).exp(),
            second.0 * (second.1 * x).exp(),
        );
        let step = (p + q - value) / (first.1 * p + second.1 * q);
        x -= step;
        if step.abs() <= 1e-13 * x.abs().max(1.0) {
            break;
        }
    }
    x.exp()
}
