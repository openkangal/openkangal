// SPDX-License-Identifier: AGPL-3.0-or-later
//! The materials applied to a part and its bodies (docs/design/materials.md).
//! The values themselves are those of `kangal-matdata` ([`data`]); the libraries
//! are in [`library`].
//!
//! Applying a material copies it into the document: a part
//! keeps its material when it is opened where the library differs or has
//! no such material. A body's material overrides the part's. A material
//! never changes geometry: it lives in its own table on the document,
//! outside the feature list, like the graphic properties, so applying or
//! removing one never rebuilds anything.

pub mod data;
pub mod library;
#[cfg(test)]
mod tests;

pub use kangal_matdata::Family;
pub use library::{Library, Shelf, LIBRARY_KEY};

use crate::doc::{Document, FeatureId};
use serde::{Deserialize, Serialize};

/// The density Measure Inertia takes for a body without a material, kg/m³:
/// that of water.
pub const DEFAULT_DENSITY: f64 = 1000.0;

/// The i18n keys of the families, in the order of [`Family::ALL`].
pub const FAMILY_KEYS: &[&str] = &[
    "mat_family_metal",
    "mat_family_plastic",
    "mat_family_wood",
    "mat_family_other",
    "mat_family_fluid",
];

/// A material: what Measure Inertia (density), analysis (the mechanical
/// and thermal values) and Shading with Material (colour) read. The plain
/// numbers are those at room temperature; zero is a value nobody gave.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub family: Family,
    /// kg/m³.
    pub density: f64,
    /// Young's modulus, MPa (N/mm²).
    pub young_modulus: f64,
    pub poisson_ratio: f64,
    /// Linear thermal expansion, 1/K.
    pub thermal_expansion: f64,
    /// Yield strength (0.2 % proof stress; for wood and brittle
    /// materials the strength the catalogue names), MPa.
    pub yield_strength: f64,
    /// The rendering colour of Shading with Material, red, green, blue.
    pub color: [u8; 3],
    /// Everything known of it: tables over temperature, curves, directions,
    /// where each value comes from. The plain numbers are taken from it.
    /// Absent: the plain numbers are all.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "data::or_none"
    )]
    pub data: Option<Box<kangal_matdata::Material>>,
}

impl Material {
    /// One of which nothing is known.
    pub const BLANK: Material = Material {
        name: String::new(),
        family: Family::Other,
        density: 0.0,
        young_modulus: 0.0,
        poisson_ratio: 0.0,
        thermal_expansion: 0.0,
        yield_strength: 0.0,
        color: [128; 3],
        data: None,
    };

    /// The density in kg/mm³, the unit masses are computed in (volumes are
    /// in mm³).
    pub fn density_per_mm3(&self) -> f64 {
        self.density * 1e-9
    }

    /// The density, kg/m³, when it is one: a file may hold any number, and
    /// zero is a value nobody gave.
    pub fn usable_density(&self) -> Option<f64> {
        (self.density.is_finite() && self.density > 0.0).then_some(self.density)
    }

    /// Are the values usable (positive density, finite numbers, a name)?
    pub fn is_valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.usable_density().is_some()
            && self.young_modulus.is_finite()
            && self.young_modulus >= 0.0
            && self.poisson_ratio.is_finite()
            && (-1.0..0.5).contains(&self.poisson_ratio)
            && self.thermal_expansion.is_finite()
            && self.yield_strength.is_finite()
            && self.yield_strength >= 0.0
    }
}

/// The built-in catalogue, in the order of its families: every material that
/// can weigh a part. Those without a density are in the material window only.
pub fn catalogue() -> Vec<Material> {
    let all = kangal_matdata::builtin::materials();
    let all = all.iter().map(Material::from_data);
    all.filter(Material::is_valid).collect()
}

/// The catalogue material called `name`.
pub fn builtin(name: &str) -> Option<Material> {
    let found = kangal_matdata::builtin::find(name)?;
    Some(Material::from_data(&found))
}

/// The material of one body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyMaterial {
    pub body: FeatureId,
    pub material: Material,
}

/// The materials applied in a document (`DocState::materials`). An entry whose
/// body no longer exists is kept and ignored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MaterialTable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Material>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<BodyMaterial>,
}

/// What a material is applied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Part,
    Body(FeatureId),
}

impl MaterialTable {
    pub fn is_empty(&self) -> bool {
        self.part.is_none() && self.bodies.is_empty()
    }

    /// The material applied to `target` itself (not inherited).
    pub fn own(&self, target: Target) -> Option<&Material> {
        match target {
            Target::Part => self.part.as_ref(),
            Target::Body(b) => self
                .bodies
                .iter()
                .find(|e| e.body == b)
                .map(|e| &e.material),
        }
    }

    /// The material of body `body`: its own, else the part's.
    pub fn of_body(&self, body: FeatureId) -> Option<&Material> {
        self.own(Target::Body(body)).or(self.part.as_ref())
    }

    /// Applies `material` to `target`, or removes its material (`None`).
    pub fn set(&mut self, target: Target, material: Option<Material>) {
        match target {
            Target::Part => self.part = material,
            Target::Body(body) => {
                self.bodies.retain(|e| e.body != body);
                if let Some(material) = material {
                    self.bodies.push(BodyMaterial { body, material });
                    self.bodies.sort_by_key(|e| e.body);
                }
            }
        }
    }
}

/// Applies `material` to `target` in `doc` (or removes it), as one undo
/// step. The part's material is also written as the standard property
/// `material` (its name), which title blocks and data management read.
pub fn apply(doc: &mut Document, targets: &[Target], material: Option<&Material>) {
    doc.checkpoint();
    for &t in targets {
        doc.state.materials.set(t, material.cloned());
        if t == Target::Part {
            doc.state.properties.material = material.map(|m| m.name.clone());
        }
    }
}

/// The name and rendering colour of the material of body `body` of `doc`
/// (its own, else the part's): what an exporter writes with the body (a 3MF
/// base material, a STEP material property). `None` without a material.
pub fn export_material(doc: &Document, body: FeatureId) -> Option<(&str, [u8; 3])> {
    doc.state
        .materials
        .of_body(body)
        .map(|m| (m.name.as_str(), m.color))
}

/// The density of body `body` in kg/mm³ and whether it comes from a
/// material (else [`DEFAULT_DENSITY`], also for a material without one).
pub fn density_of(doc: &Document, body: FeatureId) -> (f64, bool) {
    let own = doc.state.materials.of_body(body);
    match own.and_then(Material::usable_density) {
        Some(d) => (d * 1e-9, true),
        None => (DEFAULT_DENSITY * 1e-9, false),
    }
}
