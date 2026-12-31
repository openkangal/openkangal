// SPDX-License-Identifier: AGPL-3.0-or-later
//! How near a layer is to failing (docs/design/composites.md, "Failure").
//!
//! Every criterion answers with an exposure that is 1 at failure and grows in
//! proportion when all stresses grow together.

mod all;
mod between;
mod hashin;
mod laminate;
mod larc;
mod largest;
mod puck;
mod reserve;
pub mod sandwich;
mod tsai;

pub use all::{critical_of_all, ByCriterion};
pub use between::{between_layers, not_judged};
pub use laminate::{LayerReserve, Verdict};
pub use larc::held_strengths;
pub use puck::Slopes;
pub use reserve::Reserve;

use crate::error::CompositeError;
use crate::material::{Kind, PlyMaterial, StrainLimits, Strength};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    LargestStress,
    LargestStrain,
    TsaiHill,
    /// `interaction`: F12 over the root of F11 F22, between -1 and 1.
    TsaiWu {
        interaction: f64,
    },
    /// Of 1980, plane stress. Layers with one direction of fibres.
    Hashin,
    /// Plane stress. Layers with one direction of fibres.
    #[default]
    Puck,
    /// Puck with slopes of its own.
    PuckWith(Slopes),
    /// LaRC03, plane stress. Layers with one direction of fibres. `held`: thin
    /// layers between others have the strengths they have in that place.
    Larc03 {
        held: bool,
    },
}

impl Criterion {
    /// Tsai-Wu with the usual interaction of -1/2.
    pub const TSAI_WU: Criterion = Criterion::TsaiWu { interaction: -0.5 };

    /// The usual ones, in the order in which they are offered.
    pub const USUAL: [Criterion; 8] = [
        Criterion::Puck,
        Criterion::Hashin,
        Criterion::TSAI_WU,
        Criterion::TsaiHill,
        Criterion::LargestStress,
        Criterion::LargestStrain,
        Criterion::Larc03 { held: false },
        Criterion::Larc03 { held: true },
    ];

    fn is_for_one_direction(self) -> bool {
        matches!(
            self,
            Criterion::Hashin | Criterion::Puck | Criterion::PuckWith(_) | Criterion::Larc03 { .. }
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Criterion::LargestStress => "Largest stress",
            Criterion::LargestStrain => "Largest strain",
            Criterion::TsaiHill => "Tsai-Hill",
            Criterion::TsaiWu { .. } => "Tsai-Wu",
            Criterion::Hashin => "Hashin",
            Criterion::Puck | Criterion::PuckWith(_) => "Puck",
            Criterion::Larc03 { held: false } => "LaRC03",
            Criterion::Larc03 { held: true } => "LaRC03, thin layers held",
        }
    }

    /// This one, or the largest stress for a kind of layer it is not made for.
    pub fn fitting(self, kind: Kind) -> Criterion {
        match self.is_for_one_direction() && kind != Kind::OneDirection {
            true => Criterion::LargestStress,
            false => self,
        }
    }
}

/// What gives way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    FibrePull,
    FibrePush,
    /// Fibres that lie a little askew turn over under pressure.
    FibresKink,
    /// Across the fibres; in a fabric the threads along 2.
    AcrossPull,
    AcrossPush,
    Shear,
    /// Between the fibres, pulled open (Puck's mode A).
    BetweenFibresA,
    /// Between the fibres by shear under light pressure (mode B).
    BetweenFibresB,
    /// Between the fibres on a slanted plane under pressure (mode C); degrees
    /// of the crack from the normal of the layer's edge.
    BetweenFibresC {
        crack: f64,
    },
    LayersApart,
    CoreShear,
    FaceWrinkles,
    FaceDimples,
    CoreCrimps,
}

/// What a mode takes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Fibre,
    Matrix,
    /// The layers as such stay whole.
    Whole,
}

impl Mode {
    pub fn part(self, kind: Kind) -> Part {
        match self {
            Mode::FibrePull | Mode::FibrePush | Mode::FibresKink => Part::Fibre,
            Mode::AcrossPull | Mode::AcrossPush if kind == Kind::Fabric => Part::Fibre,
            Mode::AcrossPull
            | Mode::AcrossPush
            | Mode::Shear
            | Mode::BetweenFibresA
            | Mode::BetweenFibresB
            | Mode::BetweenFibresC { .. } => Part::Matrix,
            _ => Part::Whole,
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Mode::FibrePull => "fibres pulled",
            Mode::FibrePush => "fibres pushed",
            Mode::FibresKink => "fibres kink",
            Mode::AcrossPull => "pulled across the fibres",
            Mode::AcrossPush => "pushed across the fibres",
            Mode::Shear => "shear in the layer",
            Mode::BetweenFibresA => "crack between fibres, pulled open",
            Mode::BetweenFibresB => "crack between fibres by shear",
            Mode::BetweenFibresC { crack } => {
                return write!(f, "crack between fibres under pressure, at {crack:.0}°")
            }
            Mode::LayersApart => "layers apart",
            Mode::CoreShear => "shear of the core",
            Mode::FaceWrinkles => "wrinkling of a face",
            Mode::FaceDimples => "dimples of a face over the cells",
            Mode::CoreCrimps => "crimping of the core",
        };
        f.write_str(text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exposure {
    /// 1 at failure.
    pub value: f64,
    pub mode: Mode,
}

/// The larger of two; the first when equal.
pub(crate) fn larger(a: Exposure, b: Exposure) -> Exposure {
    if b.value > a.value {
        b
    } else {
        a
    }
}

/// The exposure `e` of a criterion `square + linear = 1` whose parts grow with
/// the second and the first power of the stress: `e² = square + linear e`.
pub(crate) fn of_powers(square: f64, linear: f64) -> f64 {
    0.5 * (linear + (linear * linear + 4.0 * square).max(0.0).sqrt())
}

/// A criterion with the values of one material, ready for many stresses.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Judge {
    criterion: Criterion,
    strength: Strength,
    /// For the largest strain: the limits, and strain over stress.
    strains: Option<(StrainLimits, crate::Lamina)>,
    larc: Option<larc::Larc>,
}

impl Judge {
    /// `held`: the height of the layer when it lies between others and is thin
    /// ([`Laminate::held`](crate::Laminate)); only LaRC03 asks for it.
    pub fn new(
        criterion: Criterion,
        material: &PlyMaterial,
        held: Option<f64>,
    ) -> Result<Judge, CompositeError> {
        if criterion.is_for_one_direction() && material.kind != Kind::OneDirection {
            return Err(CompositeError::OneDirectionOnly {
                material: material.name.clone(),
            });
        }
        if let Criterion::TsaiWu { interaction } = criterion {
            let inside = interaction > -1.0 && interaction < 1.0;
            if !inside {
                return Err(CompositeError::Setting(
                    "the interaction of Tsai-Wu lies between -1 and 1",
                ));
            }
        }
        if let Criterion::PuckWith(slopes) = criterion {
            slopes.check()?;
        }
        let strains = match criterion {
            Criterion::LargestStrain => Some((material.strain_limits()?, material.lamina)),
            _ => None,
        };
        // Strains alone are enough for their criterion.
        let strength = match (material.strength, strains) {
            (None, Some((l, own))) => Strength {
                pull1: l.pull1 * own.e1,
                push1: l.push1 * own.e1,
                pull2: l.pull2 * own.e2,
                push2: l.push2 * own.e2,
                shear12: l.shear12 * own.g12,
                between: None,
            },
            _ => material.strength()?,
        };
        let larc = match criterion {
            Criterion::Larc03 { held: thin } => {
                // Told as missing also where no layer is thin enough to ask.
                if thin && material.toughness.is_none() {
                    return Err(material.missing("energies of a crack between the fibres"));
                }
                Some(larc::Larc::new(material, held.filter(|_| thin))?)
            }
            _ => None,
        };
        Ok(Judge {
            criterion,
            strength,
            strains,
            larc,
        })
    }

    pub fn exposure(&self, stress: [f64; 3]) -> Exposure {
        let s = &self.strength;
        match self.criterion {
            Criterion::LargestStress => largest::stress(s, stress),
            Criterion::LargestStrain => {
                let (limits, own) = self.strains.expect("set for this criterion");
                largest::strain(&limits, own.strain_of(stress))
            }
            Criterion::TsaiHill => tsai::hill(s, stress),
            Criterion::TsaiWu { interaction } => tsai::wu(s, interaction, stress),
            Criterion::Hashin => hashin::exposure(s, stress),
            Criterion::Puck => puck::exposure(s, &Slopes::CARBON, stress),
            Criterion::PuckWith(slopes) => puck::exposure(s, &slopes, stress),
            Criterion::Larc03 { .. } => self.tried(stress),
        }
    }

    /// The exposure of a criterion that does not grow with the stress.
    fn tried(&self, stress: [f64; 3]) -> Exposure {
        let own = self.reserve([0.0; 3], stress);
        Exposure {
            value: 1.0 / own.factor,
            mode: own.mode,
        }
    }

    /// The factor on `grown` at which `constant + factor * grown` fails.
    pub fn reserve(&self, constant: [f64; 3], grown: [f64; 3]) -> Reserve {
        match &self.larc {
            Some(own) => {
                let near = largest::stress(&self.strength, grown).value;
                reserve::by_index(|s| own.index(s), near, constant, grown)
            }
            None => reserve::reserve(|s| self.exposure(s), constant, grown),
        }
    }

    /// The same of the fibres alone.
    pub fn reserve_of_fibres(&self, constant: [f64; 3], grown: [f64; 3]) -> Reserve {
        reserve::reserve(|s| self.fibres(s), constant, grown)
    }

    /// Of the fibres alone, for a layer whose matrix has failed already.
    pub fn fibres(&self, stress: [f64; 3]) -> Exposure {
        largest::along(&self.strength, stress[0])
    }
}

/// The exposure of a layer under a stress in its own axes.
pub fn exposure(
    criterion: Criterion,
    material: &PlyMaterial,
    stress: [f64; 3],
) -> Result<Exposure, CompositeError> {
    Ok(Judge::new(criterion, material, None)?.exposure(stress))
}
