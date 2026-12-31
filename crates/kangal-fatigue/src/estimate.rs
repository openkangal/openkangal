// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values estimated from the tensile strength, for a first look when no
//! tests are at hand (docs/design/fatigue.md, "Estimates"). Everything made
//! here is marked as estimated.

use crate::curve::SnCurve;
use crate::error::{positive, FatigueError};
use crate::strain::{StrainLife, StrainMean};

/// The metals the rules are known for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metal {
    Steel,
    CastSteel,
    CastIron,
    Aluminium,
    CastAluminium,
    Copper,
}

/// How the part is stressed across its section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Across {
    /// The stress falls towards the inside: bending, torsion, notches.
    #[default]
    Falling,
    /// The same over the section: a pulled rod.
    Even,
}

/// An S-N curve for a polished specimen, fully reversed: 0.9 (even stress:
/// 0.75) of the tensile strength at 1000 cycles and, at the end, a part of it
/// that depends on the metal and has an upper bound.
pub fn sn_curve(tensile: f64, metal: Metal, across: Across) -> Result<SnCurve, FatigueError> {
    positive(tensile, "the tensile strength")?;
    let (part, bound, cycles) = match metal {
        Metal::Steel | Metal::CastSteel => (0.5, 700.0, 1e6),
        Metal::CastIron => (0.4, 160.0, 1e6),
        Metal::Aluminium | Metal::CastAluminium => (0.4, 130.0, 5e8),
        Metal::Copper => (0.4, 100.0, 1e8),
    };
    let (start, load) = match across {
        Across::Falling => (0.9, 1.0),
        Across::Even => (0.75, 0.85),
    };
    let end = f64::min(part * tensile, bound) * load;
    // Only steel and iron have an endurance limit; the others go on falling.
    let limit = !matches!(
        metal,
        Metal::Aluminium | Metal::CastAluminium | Metal::Copper
    );
    Ok(SnCurve {
        points: vec![[1e3, start * tensile], [cycles, end]],
        stress_ratio: Some(-1.0),
        limit,
        estimated: true,
    })
}

/// The mean stress sensitivity `a Rm / 1000 + b`; `None` for copper, which
/// has no published values here.
pub fn mean_sensitivity(tensile: f64, metal: Metal) -> Option<f64> {
    let (a, b) = match metal {
        Metal::Steel => (0.35, -0.1),
        Metal::CastSteel => (0.35, 0.05),
        Metal::CastIron => (0.0, 0.5),
        Metal::Aluminium => (1.0, -0.04),
        Metal::CastAluminium => (1.0, 0.2),
        Metal::Copper => return None,
    };
    Some((a * tensile / 1000.0 + b).clamp(0.0, 0.99))
}

/// Strain life values after the uniform material law of Bäumel and Seeger.
/// It knows steels and aluminium (and titanium) alloys only.
pub fn strain_life(tensile: f64, young: f64, metal: Metal) -> Result<StrainLife, FatigueError> {
    positive(tensile, "the tensile strength")?;
    positive(young, "Young's modulus")?;
    let life = |sf, b, ef, c, k, n| StrainLife {
        young,
        strength: sf,
        strength_exponent: b,
        ductility: ef,
        ductility_exponent: c,
        cyclic_strength: k,
        cyclic_exponent: n,
        factor: 1.0,
        mean: StrainMean::default(),
        damage_limit: 1.0,
        estimated: true,
    };
    match metal {
        Metal::Steel | Metal::CastSteel => {
            let ratio = tensile / young;
            let psi = if ratio <= 0.003 {
                1.0
            } else {
                1.375 - 125.0 * ratio
            };
            if psi <= 0.0 {
                return Err(FatigueError::BadInput(
                    "a tensile strength within the estimate of the strain life",
                ));
            }
            let (sf, ef) = (1.5 * tensile, 0.59 * psi);
            Ok(life(sf, -0.087, ef, -0.58, 1.65 * tensile, 0.15))
        }
        Metal::Aluminium | Metal::CastAluminium => {
            let (sf, k) = (1.67 * tensile, 1.61 * tensile);
            Ok(life(sf, -0.095, 0.35, -0.69, k, 0.11))
        }
        Metal::CastIron | Metal::Copper => Err(FatigueError::BadInput(
            "a steel or an aluminium alloy, for the estimate of the strain life",
        )),
    }
}
