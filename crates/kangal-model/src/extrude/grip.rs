// SPDX-License-Identifier: AGPL-3.0-or-later
//! The axis the length of a pad or pocket is dragged along (grip.rs).

use super::*;

/// The middle of the profile on its plane, and the unit direction the first
/// limit goes in. `shape`: a point in the middle of what it makes, taken onto
/// the plane where the profile is not closed.
pub fn grip_axis(
    doc: &Document,
    built: &Build,
    ext: &Extrusion,
    kind: Kind,
    editing: Option<FeatureId>,
    shape: Option<DVec3>,
) -> Option<(DVec3, DVec3)> {
    let input = built.input(doc, editing);
    let body = input.as_deref();
    let feature = editing.unwrap_or(FeatureId(0));
    let geometry = |f: FeatureId| built.body(built.home(f));
    let found = profile_source::find(doc, built, ext.sketch, &ext.profile, body, &geometry).ok()?;
    let normal = found.plane.normal();
    let along = match &ext.direction {
        None => normal,
        Some(r) => oblique(doc, built, normal, r, feature, body, None).ok()?,
    };
    // The lengths count from where the extrusion begins.
    let mut plane = found.plane;
    plane.origin += along * (kind.sign(ext.reversed) * ext.ends.begin.unwrap_or(0.0));
    let outline = closed_profile(&found).ok().map(|p| p.outline(0.0));
    let box_of = |points: Vec<DVec3>| {
        let ends = points.into_iter().map(|p| (p, p));
        ends.reduce(|(lo, hi), (p, _)| (lo.min(p), hi.max(p)))
    };
    let at = match outline.and_then(box_of) {
        Some((lo, hi)) => (lo + hi) / 2.0,
        None => shape?,
    };
    // Onto the plane, along the direction of the extrusion.
    let at = at - along * ((at - plane.origin).dot(normal) / along.dot(normal));
    Some((at, along * kind.sign(ext.reversed)))
}
