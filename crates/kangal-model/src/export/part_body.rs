// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body of a part as the exchange files hold it: its look, its STEP body
//! and what a STEP export says of meshes it left out
//! (docs/design/step-export.md).

use crate::doc::FeatureId;
use crate::export;
use kangal_kernel::brep::Solid;

/// The tightest a STEP file fits curves that have no exact form, mm: the
/// dialog's tolerance is for meshes, a STEP file is read back exactly.
pub const STEP_FIT: f64 = 1e-3;

/// What body `feature` of `doc` looks like and is made of, as exporters
/// write it: its graphic colour, else its material's (the colour Shading
/// with Material shows), and its material's name
/// (`material::export_material`).
pub fn appearance(doc: &crate::doc::Document, feature: FeatureId) -> export::Appearance {
    let material = crate::material::export_material(doc, feature);
    export::Appearance {
        colour: doc
            .state
            .graphics
            .of(feature)
            .fill
            .or(material.map(|m| m.1)),
        material: material.map(|m| m.0.to_owned()),
    }
}

/// A body of a part as a STEP file holds it: its B-rep (or triangles), its
/// colour (its own, else its material's), its material and the faces
/// painted otherwise.
pub fn step_body(
    doc: &crate::doc::Document,
    shape: &crate::build::Shape,
    name: &str,
) -> export::step::Body {
    let graphics = &doc.state.graphics;
    let look = appearance(doc, shape.feature);
    let colour = look.colour;
    let face_colours = if shape.is_mesh() {
        Vec::new()
    } else {
        let looks = graphics.looks(shape.feature, &shape.named());
        looks
            .iter()
            .enumerate()
            .filter_map(|(k, look)| {
                let c = look.color?;
                (Some(c) != colour).then_some((k, c))
            })
            .collect()
    };
    export::step::Body {
        name: name.to_owned(),
        solid: if shape.is_mesh() {
            Solid::default()
        } else {
            shape.solid.clone()
        },
        mesh: shape.is_mesh().then(|| shape.mesh.clone()),
        colour,
        face_colours,
        material: look.material,
    }
}

/// The note a STEP export leaves when mesh bodies did not fit its budget.
pub fn skipped_note(skipped: &[String]) -> Option<(&'static str, String)> {
    (!skipped.is_empty()).then(|| ("note_step_meshes_skipped", skipped.join(", ")))
}
