// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which material each body of a study has, with a default for the others
//! (docs/design/material-data.md).

use crate::elastic::Matrix6;
use crate::error::{DataError, PropertyError};
use crate::frame::Frame;
use crate::material::Material;
use crate::needs::{Needs, Readiness, TemperatureRange};
use crate::property::Property;
use serde::{Deserialize, Serialize};

/// A material on a body: a copy, so the study keeps it when a library
/// changes, and the directions of a material that has some.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialUse {
    pub material: Material,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
}

impl From<Material> for MaterialUse {
    fn from(material: Material) -> Self {
        MaterialUse {
            material,
            frame: None,
        }
    }
}

impl MaterialUse {
    /// The frame for `property`: the model axes when the property has no
    /// directions; refused when it has and the body gives none.
    fn frame_for(&self, property: Property) -> Result<Frame, PropertyError> {
        if !self.material.is_directional(property) {
            return Ok(Frame::MODEL);
        }
        let frame = self.frame.ok_or(DataError::NoFrame.of(property))?;
        frame.check().map_err(|e| e.of(property))?;
        Ok(frame)
    }

    /// The stiffness (MPa) in the axes of the model.
    pub fn stiffness_at(&self, t: f64) -> Result<Matrix6, PropertyError> {
        let d = self.material.stiffness_at(t)?;
        if !self.material.is_directional(Property::Elasticity) {
            return Ok(d);
        }
        Ok(self.frame_for(Property::Elasticity)?.turn_stiffness(&d))
    }

    /// The conductivity tensor, mW/(mm·K), in the axes of the model.
    pub fn conductivity_at(&self, t: f64) -> Result<[[f64; 3]; 3], PropertyError> {
        let k = self.material.conductivity_at(t)?;
        Ok(self.frame_for(Property::Conductivity)?.turn_principal(k))
    }

    /// The free thermal strain in the axes of the model, in the order
    /// `xx yy zz yz xz xy` with engineering shear.
    pub fn thermal_strain_at(&self, t: f64, free: f64) -> Result<[f64; 6], PropertyError> {
        let e = self.material.thermal_strain_at(t, free)?;
        Ok(self.frame_for(Property::Expansion)?.turn_strain(e))
    }

    /// [`Material::check_for`], and the directions where they are needed.
    pub fn check_for(&self, needs: &Needs, range: TemperatureRange) -> Readiness {
        let mut out = self.material.check_for(needs, range);
        for &p in &needs.required {
            out.missing.extend(self.frame_for(p).err());
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry<B> {
    body: B,
    #[serde(rename = "use")]
    material: MaterialUse,
}

/// The materials of a study. `B` names a body: an id, a part and a body, a
/// component of a product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment<B> {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default: Option<MaterialUse>,
    /// Sorted by body.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    bodies: Vec<Entry<B>>,
}

impl<B> Default for Assignment<B> {
    fn default() -> Self {
        Assignment {
            default: None,
            bodies: Vec::new(),
        }
    }
}

/// What one body lacks. `state` is `None` when it has no material at all.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyReadiness<B> {
    pub body: B,
    pub state: Option<Readiness>,
}

impl<B> BodyReadiness<B> {
    pub fn is_ready(&self) -> bool {
        self.state.as_ref().is_some_and(Readiness::is_ready)
    }
}

impl<B: Ord + Clone> Assignment<B> {
    /// Sets the material of every body without its own.
    pub fn set_default(&mut self, material: Option<MaterialUse>) {
        self.default = material;
    }

    pub fn default_use(&self) -> Option<&MaterialUse> {
        self.default.as_ref()
    }

    /// Gives `body` its own material, or takes it back to the default.
    pub fn set(&mut self, body: B, material: Option<MaterialUse>) {
        self.bodies.retain(|e| e.body != body);
        if let Some(material) = material {
            let i = self.bodies.partition_point(|e| e.body < body);
            self.bodies.insert(i, Entry { body, material });
        }
    }

    /// The material `body` has of its own.
    pub fn own(&self, body: &B) -> Option<&MaterialUse> {
        self.bodies
            .iter()
            .find(|e| e.body == *body)
            .map(|e| &e.material)
    }

    /// The material of `body`: its own, else the default.
    pub fn of(&self, body: &B) -> Option<&MaterialUse> {
        self.own(body).or(self.default.as_ref())
    }

    /// The bodies with a material of their own, rising.
    pub fn assigned(&self) -> impl Iterator<Item = (&B, &MaterialUse)> {
        self.bodies.iter().map(|e| (&e.body, &e.material))
    }

    /// The check of every body of a study, in the order given.
    pub fn check_for(
        &self,
        bodies: &[B],
        needs: &Needs,
        range: TemperatureRange,
    ) -> Vec<BodyReadiness<B>> {
        bodies
            .iter()
            .map(|b| BodyReadiness {
                body: b.clone(),
                state: self.of(b).map(|u| u.check_for(needs, range)),
            })
            .collect()
    }
}
