// SPDX-License-Identifier: AGPL-3.0-or-later
//! The body that is checked, and what it is made of.

use crate::command::{Cx, SelItem};
use crate::doc::FeatureId;
use crate::material::{density_of, Family};
use kangal_make::sheet::Metal;
use kangal_make::shop::Stuff;

/// Metals lighter than this are cut as light ones, kg/m³.
const LIGHT: f64 = 5000.0;

/// Does a solid with faces stand for `body`?
pub fn is_solid(cx: &Cx, body: FeatureId) -> bool {
    let shape = cx.build.shape(body);
    shape.is_some_and(|s| !s.solid.lumps.is_empty() && !s.solid.faces.is_empty())
}

/// The body an item stands for, when it has a solid.
pub fn picked(cx: &Cx, item: &SelItem) -> Option<FeatureId> {
    let (SelItem::Feature(id) | SelItem::Sub { feature: id, .. }) = item else {
        return None;
    };
    let own = cx.doc.body_of(*id).unwrap_or(*id);
    Some(cx.build.home(own)).filter(|b| is_solid(cx, *b))
}

/// The body selected, else the one in work, else the first with a solid.
pub fn first(cx: &Cx) -> Option<FeatureId> {
    let selected = cx.selection.iter().find_map(|i| picked(cx, i));
    let in_work = || {
        let body = cx.doc.in_work_body()?;
        picked(cx, &SelItem::Feature(body))
    };
    let any = || {
        let mut all = cx.doc.bodies().into_iter();
        all.find_map(|b| picked(cx, &SelItem::Feature(b)))
    };
    selected.or_else(in_work).or_else(any)
}

/// The name of the body's material; empty when none was applied.
pub fn material(cx: &Cx, body: FeatureId) -> String {
    let own = cx.doc.state.materials.of_body(body);
    own.map_or_else(String::new, |m| m.name.clone())
}

/// What bending needs to know of the body's metal.
pub fn metal(cx: &Cx, body: FeatureId) -> Metal {
    let own = cx.doc.state.materials.of_body(body);
    own.map_or_else(Metal::default, |m| Metal {
        least_bend: m.least_bend(),
        breaking_strain: m.breaking_strain(),
        tensile: m.tensile_strength(),
        yields: (m.yield_strength > 0.0 && m.young_modulus > 0.0)
            .then_some([m.yield_strength, m.young_modulus]),
    })
}

/// Young's modulus and Poisson's ratio of the body's material.
pub fn elastic(cx: &Cx, body: FeatureId) -> Option<[f64; 2]> {
    let own = cx.doc.state.materials.of_body(body)?;
    (own.young_modulus > 0.0).then_some([own.young_modulus, own.poisson_ratio])
}

/// Steel, kg/m³: what a part without a material is taken to be made of.
const STEEL: f64 = 7850.0;

/// What the body's material cuts like, its density in kg/m³, and whether a
/// material was applied. Without one it is steel in both, so that the price
/// a kilogram and the weight belong to the same stuff.
pub fn stuff(cx: &Cx, body: FeatureId) -> (Stuff, f64, bool) {
    let (density, own) = density_of(&cx.doc, body);
    if !own {
        return (Stuff::Steel, STEEL, false);
    }
    let density = density * 1e9;
    let material = cx.doc.state.materials.of_body(body);
    let stuff = match material.map(|m| m.family) {
        Some(Family::Plastic | Family::Wood) => Stuff::Plastic,
        _ if density < LIGHT => Stuff::LightMetal,
        _ => Stuff::Steel,
    };
    (stuff, density, own)
}
