// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a layer is made of.

use crate::error::CompositeError;
use crate::matrix::Matrix3;
use serde::{Deserialize, Serialize};

/// How a layer is built. Rules and criteria ask for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Fibres along 1 only.
    #[default]
    OneDirection,
    /// Threads along 1 and 2.
    Fabric,
    /// Light and thick, between two faces.
    Core,
    /// The same in every direction: foil, resin, mat.
    Even,
}

/// The elasticity and expansion of a layer: 1 along the fibres, 2 across them
/// in the layer, 3 through it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lamina {
    pub e1: f64,
    pub e2: f64,
    /// Contraction along 2 under a pull along 1.
    pub nu12: f64,
    pub g12: f64,
    pub g13: f64,
    pub g23: f64,
    /// Strain along 1 and 2 per kelvin.
    #[serde(default)]
    pub heat: [f64; 2],
    /// Strain along 1 and 2 per mass of water over dry mass.
    #[serde(default)]
    pub moisture: [f64; 2],
    /// Strain along 1 and 2 when the resin hardens; shrinking is below 0.
    #[serde(default, skip_serializing_if = "no_shrink")]
    pub shrink: [f64; 2],
}

fn no_shrink(v: &[f64; 2]) -> bool {
    *v == [0.0; 2]
}

impl Lamina {
    /// Fibres along 1; the shear through the layer is that in the layer along
    /// the fibres, and `g23` of a body that is even across them with 0.4 as its
    /// Poisson's ratio there (an estimate).
    pub fn new(e1: f64, e2: f64, nu12: f64, g12: f64) -> Lamina {
        Lamina {
            e1,
            e2,
            nu12,
            g12,
            g13: g12,
            g23: e2 / 2.8,
            heat: [0.0; 2],
            moisture: [0.0; 2],
            shrink: [0.0; 2],
        }
    }

    /// The same in every direction.
    pub fn even(young: f64, poisson: f64) -> Lamina {
        let g = 0.5 * young / (1.0 + poisson);
        Lamina {
            g13: g,
            g23: g,
            ..Lamina::new(young, young, poisson, g)
        }
    }

    pub fn with_heat(self, along: f64, across: f64) -> Lamina {
        Lamina {
            heat: [along, across],
            ..self
        }
    }

    pub fn with_moisture(self, along: f64, across: f64) -> Lamina {
        Lamina {
            moisture: [along, across],
            ..self
        }
    }

    pub fn with_shrink(self, along: f64, across: f64) -> Lamina {
        Lamina {
            shrink: [along, across],
            ..self
        }
    }

    pub(crate) fn possible(&self) -> bool {
        let stiff = [self.e1, self.e2, self.g12, self.g13, self.g23];
        let free = self.heat.iter().chain(&self.moisture).chain(&self.shrink);
        stiff.iter().all(|v| *v > 0.0 && v.is_finite())
            && self.nu12 * self.nu12 * self.e2 < self.e1
            && free.into_iter().all(|v| v.is_finite())
    }

    /// Stress over strain in the axes of the layer, no stress through it.
    pub fn stiffness(&self) -> Matrix3 {
        let by = 1.0 - self.nu12 * self.nu12 * self.e2 / self.e1;
        let mixed = self.nu12 * self.e2 / by;
        [
            [self.e1 / by, mixed, 0.0],
            [mixed, self.e2 / by, 0.0],
            [0.0, 0.0, self.g12],
        ]
    }

    /// The strain of a stress.
    pub fn strain_of(&self, [s1, s2, s12]: [f64; 3]) -> [f64; 3] {
        [
            (s1 - self.nu12 * s2) / self.e1,
            s2 / self.e2 - self.nu12 * s1 / self.e1,
            s12 / self.g12,
        ]
    }
}

/// Strengths of a layer, all as positive numbers in MPa.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strength {
    pub pull1: f64,
    pub push1: f64,
    pub pull2: f64,
    pub push2: f64,
    pub shear12: f64,
    /// Between the layers, along the fibres and across them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<[f64; 2]>,
}

impl Strength {
    pub(crate) fn possible(&self) -> bool {
        let own = [self.pull1, self.push1, self.pull2, self.push2, self.shear12];
        own.iter()
            .chain(self.between.iter().flatten())
            .all(|v| *v > 0.0 && v.is_finite())
    }
}

/// The largest strains of a layer, all as positive numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrainLimits {
    pub pull1: f64,
    pub push1: f64,
    pub pull2: f64,
    pub push2: f64,
    pub shear12: f64,
}

/// What only a core has.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Core {
    /// Young's modulus through the thickness.
    pub e3: f64,
    /// Width of a cell of a honeycomb; `None` for foam and wood.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlyMaterial {
    pub name: String,
    #[serde(default)]
    pub kind: Kind,
    /// Of one cured layer.
    pub thickness: f64,
    pub lamina: Lamina,
    /// kg/mm³.
    #[serde(default)]
    pub density: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<Strength>,
    /// Those of the strengths over the moduli when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strains: Option<StrainLimits>,
    /// What a crack between the fibres takes per area, N/mm: pulled open, and
    /// sheared. The strengths of a thin layer held by its neighbours need it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<Core>,
    /// Of the roll.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Of the other rolls it comes on, mm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_widths: Vec<f64>,
    /// Change of the right angle between the threads in degrees: from the first
    /// on it is marked, the second one is not to be passed.
    #[serde(default = "shear_limits")]
    pub shear_limits: [f64; 2],
    /// Money per area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// Where the values come from, in words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

fn shear_limits() -> [f64; 2] {
    [15.0, 30.0]
}

impl PlyMaterial {
    pub fn new(name: &str, kind: Kind, thickness: f64, lamina: Lamina) -> PlyMaterial {
        PlyMaterial {
            name: name.into(),
            kind,
            thickness,
            lamina,
            density: 0.0,
            strength: None,
            strains: None,
            toughness: None,
            core: None,
            width: None,
            more_widths: Vec::new(),
            shear_limits: shear_limits(),
            cost: None,
            source: String::new(),
        }
    }

    pub fn check(&self) -> Result<(), CompositeError> {
        let good_core = self.core.is_none_or(|c| {
            c.e3 > 0.0 && c.e3.is_finite() && c.cell.is_none_or(|w| w > 0.0 && w.is_finite())
        });
        if !self.lamina.possible() || !good_core {
            return Err(CompositeError::Elasticity(self.name.clone()));
        }
        if self.strength.is_some_and(|s| !s.possible()) {
            return Err(self.missing("strengths above zero"));
        }
        let good = |v: &f64| *v > 0.0 && v.is_finite();
        if !self.toughness.iter().flatten().all(good) {
            return Err(self.missing("energies of a crack above zero"));
        }
        if !self.widths().iter().all(good) {
            return Err(self.missing("widths of its rolls above zero"));
        }
        Ok(())
    }

    /// Of all rolls it comes on, rising; none: they are not known.
    pub fn widths(&self) -> Vec<f64> {
        let mut out: Vec<f64> = self
            .width
            .iter()
            .chain(&self.more_widths)
            .copied()
            .collect();
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    }

    pub(crate) fn missing(&self, value: &'static str) -> CompositeError {
        CompositeError::Missing {
            material: self.name.clone(),
            value,
        }
    }

    pub fn strength(&self) -> Result<Strength, CompositeError> {
        self.strength.ok_or_else(|| self.missing("strengths"))
    }

    pub fn strain_limits(&self) -> Result<StrainLimits, CompositeError> {
        if let Some(own) = self.strains {
            return Ok(own);
        }
        let s = self.strength()?;
        Ok(StrainLimits {
            pull1: s.pull1 / self.lamina.e1,
            push1: s.push1 / self.lamina.e1,
            pull2: s.pull2 / self.lamina.e2,
            push2: s.push2 / self.lamina.e2,
            shear12: s.shear12 / self.lamina.g12,
        })
    }
}
