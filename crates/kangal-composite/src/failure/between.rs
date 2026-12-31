// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shear between layers.

use super::{Exposure, Mode};
use crate::error::CompositeError;
use crate::material::{Kind, PlyMaterial};

/// The exposure of the shear stresses `13 23` in the axes of a layer: that of
/// the bond between layers, in a core that of the core.
pub fn between_layers(material: &PlyMaterial, shear: [f64; 2]) -> Result<Exposure, CompositeError> {
    let strengths = material.strength()?.between;
    let [along, across] =
        strengths.ok_or_else(|| material.missing("strength in shear between the layers"))?;
    Ok(Exposure {
        value: (shear[0] / along).hypot(shear[1] / across),
        mode: match material.kind {
            Kind::Core => Mode::CoreShear,
            _ => Mode::LayersApart,
        },
    })
}

/// What cannot be judged of layers of `materials` because a strength is not
/// known, each material once: its name, and what is left out. A result says it;
/// silence would read as if it held.
pub fn not_judged<'a>(
    materials: impl IntoIterator<Item = &'a PlyMaterial>,
) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    for m in materials {
        if m.strength.and_then(|s| s.between).is_some() {
            continue;
        }
        let what = match m.kind {
            Kind::Core => "shear of the core",
            _ => "coming apart between the layers",
        };
        if !out.iter().any(|(name, _)| *name == m.name) {
            out.push((m.name.clone(), what));
        }
    }
    out
}
