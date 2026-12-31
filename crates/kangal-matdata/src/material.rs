// SPDX-License-Identifier: AGPL-3.0-or-later
//! A material: its values by physics, each given or not
//! (docs/design/material-data.md).

use crate::curve::{CreepRupture, Magnetization, SnCurves, StressStrain};
use crate::damping::Damping;
use crate::elastic::Elasticity;
use crate::expansion::Expansion;
use crate::lists::{FrictionPair, ProcessFit};
use crate::property::Property;
use crate::sets::{
    CrackGrowth, CreepRate, CyclicCurve, FastFlow, Hardness, MeltFlow, MeltVolume, Relaxation,
    Rubber, StrainLife, StrengthAlong, Sutherland,
};
use crate::special::SpecialLaw;
use crate::value::{Directional, Value};
use serde::{Deserialize, Serialize};

/// The families of the library, with the names of the design side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Family {
    #[default]
    Metal,
    Plastic,
    Wood,
    Other,
    /// Gases and liquids: what a flow is made of.
    Fluid,
}

impl Family {
    pub const ALL: [Family; 5] = [
        Family::Metal,
        Family::Plastic,
        Family::Wood,
        Family::Other,
        Family::Fluid,
    ];

    /// Its place in [`Family::ALL`].
    pub fn index(self) -> usize {
        Family::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            Family::Metal => "Metal",
            Family::Plastic => "Plastic",
            Family::Wood => "Wood",
            Family::Other => "Other",
            Family::Fluid => "Fluid",
        }
    }
}

/// A material. A property that is `None` is not known, which is different
/// from zero.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    #[serde(default)]
    pub family: Family,
    /// The branch of the library's tree inside the family (`Stainless
    /// steels`); empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Also the names of the same grade in other standards: a search looks
    /// here too.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The rendering colour, red, green, blue.
    #[serde(default = "grey")]
    pub color: [u8; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elasticity: Option<Elasticity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expansion: Option<Expansion>,
    /// Yield strength or 0.2 % proof stress.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_strength: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tensile_strength: Option<Value>,
    /// Where it is more than the strength in tension: cast iron, concrete,
    /// ceramics, plastics. Not given: it is not known to differ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compressive_strength: Option<Value>,
    #[serde(default, skip_serializing_if = "StrengthAlong::is_empty")]
    pub strength_along: StrengthAlong,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conductivity: Option<Directional>,
    /// At constant pressure, per mass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heat_capacity: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sn_curve: Option<SnCurves>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stress_strain: Option<StressStrain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damping: Option<Damping>,
    /// More S-N curves, each at a stress ratio of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sn_other_ratios: Vec<SnCurves>,
    /// 0: the yield surface grows (isotropic), 1: it moves (kinematic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinematic_share: Option<Value>,
    /// How it carries more when it is strained fast.
    #[serde(default, skip_serializing_if = "FastFlow::is_empty")]
    pub fast_flow: FastFlow,
    /// The true plastic strain at which it breaks. Strain gathers in one row of
    /// elements, so the value holds for the size of element it was found with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaking_strain: Option<Value>,
    #[serde(default, skip_serializing_if = "Rubber::is_empty")]
    pub rubber: Rubber,
    #[serde(default, skip_serializing_if = "Relaxation::is_empty")]
    pub relaxation: Relaxation,
    /// Counts instead of the curves where a study follows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_law: Option<SpecialLaw>,
    /// Its plastic strain at break by the state of stress, one of
    /// [`crate::LawKind::BREAKING`]. It goes before `breaking_strain`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaking_by_state: Option<SpecialLaw>,
    /// What a mean stress takes off the endurance limit, by the mean, at a
    /// stress ratio of 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_sensitivity: Option<Value>,
    #[serde(default, skip_serializing_if = "StrainLife::is_empty")]
    pub strain_life: StrainLife,
    #[serde(default, skip_serializing_if = "CyclicCurve::is_empty")]
    pub cyclic_curve: CyclicCurve,
    #[serde(default, skip_serializing_if = "CreepRupture::is_empty")]
    pub creep_rupture: CreepRupture,
    #[serde(default, skip_serializing_if = "CreepRate::is_empty")]
    pub creep_rate: CreepRate,
    /// The share of the radiation of a black body, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissivity: Option<Value>,
    /// Where melting starts: the solidus of an alloy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melting_temperature: Option<Value>,
    /// Where all of it is liquid; not given where it is not known, and equal
    /// to the start for a pure metal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melting_end: Option<Value>,
    /// Heat that melting takes up without getting hotter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latent_heat: Option<Value>,
    /// The same in every direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resistivity: Option<Value>,
    /// That of empty space is 1; the same in every direction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permittivity: Option<Value>,
    /// It changes with the frequency; the note says at which it was measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_tangent: Option<Value>,
    /// Of a layer about a millimetre thick; thinner ones stand more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dielectric_strength: Option<Value>,
    /// That of empty space is 1; the same in every direction. Of a magnet the
    /// slope on which its flux density goes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permeability: Option<Value>,
    /// Counts before `permeability`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magnetization: Option<Magnetization>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remanence: Option<Value>,
    /// Where the polarization of a magnet is gone, HcJ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coercivity: Option<Value>,
    /// The highest temperature for a long time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_temperature: Option<Value>,
    /// Of one kilogram of an ideal gas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gas_constant: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viscosity: Option<Value>,
    /// Counts while there is no `viscosity`.
    #[serde(default, skip_serializing_if = "Sutherland::is_empty")]
    pub sutherland: Sutherland,
    /// Of a plastic that is moulded.
    #[serde(default, skip_serializing_if = "MeltFlow::is_empty")]
    pub melt_flow: MeltFlow,
    #[serde(default, skip_serializing_if = "MeltVolume::is_empty")]
    pub melt_volume: MeltVolume,
    /// In plane strain, K1c.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fracture_toughness: Option<Value>,
    #[serde(default, skip_serializing_if = "CrackGrowth::is_empty")]
    pub crack_growth: CrackGrowth,
    #[serde(default, skip_serializing_if = "Hardness::is_empty")]
    pub hardness: Hardness,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub friction: Vec<FrictionPair>,
    /// The cutting speed for the same life of the tool, by that of a reference
    /// steel; the source names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machinability: Option<Value>,
    /// The least inside radius of a cold bend by 90 degrees over the thickness
    /// of the sheet. Thicker sheet and a bend along the rolling direction
    /// want more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least_bend: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<ProcessFit>,
}

/// Do two names mean the same material? Case and outer spaces do not count.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn grey() -> [u8; 3] {
    [160, 160, 160]
}

impl Material {
    pub fn new(name: &str, family: Family) -> Material {
        Material {
            name: name.into(),
            family,
            color: grey(),
            ..Material::default()
        }
    }

    /// Does `property` differ along the material axes?
    pub fn is_directional(&self, property: Property) -> bool {
        match property {
            Property::Elasticity => self.elasticity.as_ref().is_some_and(|e| !e.is_isotropic()),
            Property::Expansion => self.expansion.as_ref().is_some_and(|e| !e.alpha.is_same()),
            Property::Conductivity => self.conductivity.as_ref().is_some_and(|c| !c.is_same()),
            _ => false,
        }
    }
}
