// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts that stand for their solids (docs/design/analysis-bodies.md):
//! where the axis lies now, of what the bolt is made, and whether the holes
//! it goes through are still there.

use crate::analysis::{Analysis, Behaviour, Connection, FoundBolt, Study, Support};
use crate::analysis_bodies::{face_of_source, material_of_body};
use crate::analysis_source::Source;
use crate::analysis_state::resolved;
use crate::analysis_symbols::weighted_middle;
use crate::build::Shape;
use crate::doc::FeatureId;
use crate::material::Material;
use glam::DVec3;
use kangal_kernel::surface::Surface;
use std::borrow::Cow;

/// How far the axis of a hole may lie beside that of its bolt, as a part of
/// the diameter: a hole with clearance is not always concentric.
const BESIDE: f64 = 0.25;

/// The solid with the shank.
fn shank(bolt: &FoundBolt) -> Option<FeatureId> {
    bolt.fasteners.first().map(|f| f.shown())
}

/// The two ends of the clamped length in the analysed document, mm: under
/// the head, and at the nut or where the thread begins.
fn axis_now(bolt: &FoundBolt, source: &Source) -> Option<[DVec3; 2]> {
    let at = source.placed_as(shank(bolt)?)?.at;
    let start = at.point(bolt.origin.into());
    let along = at.direction(bolt.axis.into()).normalize_or_zero();
    Some([start, start + along * bolt.clamped_length])
}

/// The ends of the beam connection `c` puts in place of a bolt: the axis
/// found, or for one made by hand the line between the middles of its
/// sides.
pub fn axis_of_bolt(a: &Analysis, c: &Connection, source: &Source) -> Option<[DVec3; 2]> {
    if let Some(found) = &c.bolt {
        return axis_now(found, source);
    }
    let middle = |supports: Vec<Support>| {
        let on = supports.iter().filter_map(|s| face_of_source(source, s));
        let parts = on.map(|(solid, face)| weighted_middle(solid, &[face]));
        let (sum, area) = parts.fold((DVec3::ZERO, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        (area > 0.0).then(|| sum / area)
    };
    let ends = [
        middle(a.faces_of_side(&c.first))?,
        middle(a.faces_of_side(&c.second))?,
    ];
    (ends[0].distance(ends[1]) > 0.0).then_some(ends)
}

/// The diameter of the bolt of `c`: the one given, else the one found.
pub fn diameter_of(c: &Connection) -> Option<f64> {
    let Behaviour::Bolt(values) = c.behaviour else {
        return None;
    };
    values.diameter.or(c.bolt.as_ref().map(|b| b.diameter))
}

/// The diameter of a usual head in shank diameters, where none is known.
pub const USUAL_HEAD: f64 = 1.6;

/// The outer radius of the ring the bolt of `c` presses on at each end, mm:
/// as given, as found, or that of a usual head.
pub fn bearing_of(c: &Connection) -> Option<[f64; 2]> {
    let Behaviour::Bolt(values) = c.behaviour else {
        return None;
    };
    if let Some(head) = values.head {
        return Some([head / 2.0; 2]);
    }
    let found = c.bolt.as_ref().and_then(|b| b.bearing);
    found.or_else(|| Some([diameter_of(c)? * USUAL_HEAD / 2.0; 2]))
}

/// The material of the bolt of `c`: that of the body with the shank; of one
/// made by hand that of the body its first side is on.
pub fn material_of_bolt<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
    c: &Connection,
) -> Option<Cow<'a, Material>> {
    let shown = match &c.bolt {
        Some(found) => shank(found)?,
        None => a.faces_of_side(&c.first).first()?.shown(),
    };
    match a.body_shown(shown) {
        Some(b) => material_of_body(a, study, source, b),
        None => resolved(None, source.material(shown), a.temperature),
    }
}

/// Has `solid` a hole about the line?
fn has_hole(solid: &Shape, [from, to]: [DVec3; 2], diameter: f64) -> bool {
    let along = (to - from).normalize_or_zero();
    solid.solid.faces.iter().any(|f| {
        let axis = match &f.surface {
            Surface::Cylinder(c) => (c.frame.origin, c.frame.z),
            Surface::Cone(c) => (c.frame.origin, c.frame.z),
            _ => return false,
        };
        let off = (axis.0 - from).cross(along).length();
        axis.1.dot(along).abs() > 0.999 && off <= BESIDE * diameter
    })
}

/// Does connection `c` stand for a bolt that is gone, or whose holes are no
/// longer around it?
pub fn bolt_moved(a: &Analysis, c: &Connection, source: &Source) -> bool {
    let Some(bolt) = c.replaces_bolt() else {
        return false;
    };
    let Some(axis) = axis_now(bolt, source) else {
        return true;
    };
    let holds = |supports: Vec<Support>| {
        let mut solids: Vec<&Shape> = (supports.iter())
            .filter_map(|s| face_of_source(source, s).map(|f| f.0))
            .collect();
        solids.dedup_by_key(|s| s.feature);
        // A face that is lost is reported as such.
        solids.is_empty() || solids.iter().any(|s| has_hole(s, axis, bolt.diameter))
    };
    !(holds(a.faces_of_side(&c.first)) && holds(a.faces_of_side(&c.second)))
}
