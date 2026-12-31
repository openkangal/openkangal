// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Part (docs/design/standard-parts.md section 4): a screw, a
//! bearing, a length of beam as one feature. It keeps what was chosen, not
//! the solid: `kangal_standard` makes the solid of the size again at every
//! update, here it is placed in the part and its faces are named.
//!
//! Names: `Side` with the number the family gives a face. A size or a length
//! chosen later keeps the numbers, so a constraint on the head of a screw
//! holds.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{DocState, Document, FeatureId, FeatureKind, Reference};
use crate::material::{self, Material, Target};
use crate::naming::{FaceName, Role};
use crate::product::SourceKind;
use crate::sketch::ElementId;
use crate::transformation::{resolve, Geometry};
use glam::{DMat3, DVec3};
use kangal_kernel::hlr::ThreadCylinder;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};

/// The families, their data and shapes.
pub use kangal_standard as library;
use kangal_standard::{Choice, Refusal};

/// The least sine of the angle between axis and plane at which they meet.
const LEAST_SLOPE: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StandardPart {
    /// Family, size, length and class; everything else follows.
    pub choice: Choice,
    /// The plane it sits on; its axis is the normal. Without one, the plane
    /// square to `axis` through its origin, else the part's XY plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    /// What its axis passes through: a point, a line or a round face.
    /// Without it, the point of the plane closest to the part's origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Reference>,
    /// Turned over: the head looks against the normal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    /// Turned about its axis from the x of the plane, radians, counter-clockwise
    /// seen from its head (parameter `Turn`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl StandardPart {
    pub fn new(choice: Choice) -> StandardPart {
        StandardPart {
            choice,
            plane: None,
            axis: None,
            reversed: false,
            turn: 0.0,
        }
    }

    /// Features it is placed by.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.plane.iter().chain(&self.axis);
        picked.flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.plane.iter_mut().chain(&mut self.axis)
    }
}

/// The solid the feature adds to its body.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &StandardPart,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let place = placement(doc, built, data, feature, input)?;
    let shape = library::shape(&data.choice).map_err(failure)?;
    let me = feature.unwrap_or(FeatureId(0));
    let name = |n: &u32| FaceName::new(me, Role::Side, ElementId(*n), 0);
    let faces = shape.faces.iter().map(name).collect();
    Ok(Body::new(shape.solid.transformed(&place), faces))
}

/// The threads of the standard parts in `doc`, updated to `built`, where they
/// stand in it.
pub fn threads(doc: &Document, built: &Build) -> Vec<ThreadCylinder> {
    let mut out = Vec::new();
    for f in &doc.state.features {
        let FeatureKind::StandardPart(data) = &f.kind else {
            continue;
        };
        if built.failed(f.id) {
            continue;
        }
        let input = built.input(doc, Some(f.id));
        let place = placement(doc, built, data, Some(f.id), input.as_deref());
        let (Ok(at), Ok(shape)) = (place, library::shape(&data.choice)) else {
            continue;
        };
        out.extend(shape.threads.iter().map(|t| {
            let run = ThreadCylinder {
                origin: DVec3::Z * t.from,
                axis: DVec3::Z * (t.to - t.from).signum(),
                length: t.length(),
                diameter: t.size.diameter,
                pitch: t.size.pitch,
                internal: t.internal,
            };
            run.transformed(&at)
        }));
    }
    out
}

/// The standard part the whole document is: the one solid feature of a part
/// made for it, with nothing after it.
pub fn whole_part(doc: &Document) -> Option<(FeatureId, &StandardPart)> {
    let features = &doc.state.features;
    let mut solids = features.iter().filter(|f| f.kind.is_solid_feature());
    match (solids.next(), solids.next()) {
        (Some(f), None) => match &f.kind {
            FeatureKind::StandardPart(p) => Some((f.id, p)),
            _ => None,
        },
        _ => None,
    }
}

/// Writes what `choice` is into the properties of a part document made of
/// it: its designation as part number, its name, its standard, its material.
/// What a user wrote there stays: only what `before` had written changes.
pub fn describe(state: &mut DocState, before: Option<&Choice>, choice: &Choice) {
    let Some(new) = Words::of(choice) else {
        return;
    };
    let old = before.and_then(Words::of);
    let own = &mut state.properties;
    let texts = [
        (&mut own.part_number, 0),
        (&mut own.description, 1),
        (&mut own.nomenclature, 2),
    ];
    for (at, k) in texts {
        let ours = old.as_ref().map(|o| o.texts[k].as_str());
        if at.as_deref() == ours.filter(|t| !t.is_empty()) {
            *at = Some(new.texts[k].clone()).filter(|t| !t.is_empty());
        }
    }
    if before.is_none() {
        state.name = file_name(&new.texts[0]);
        own.source = SourceKind::Bought;
        own.material = new.material.as_ref().map(|m| m.name.clone());
        state.materials.set(Target::Part, new.material);
    }
}

/// What the properties say about a part.
struct Words {
    /// Designation, name, standard; empty where there is none.
    texts: [String; 3],
    material: Option<Material>,
}

impl Words {
    fn of(choice: &Choice) -> Option<Words> {
        let data = library::data(choice).ok()?;
        let about = library::catalogue::family(&choice.family)?.about();
        Some(Words {
            texts: [data.designation, about.name.into(), about.standard.into()],
            material: material::builtin(data.material.name),
        })
    }
}

/// A designation as a file can be called.
fn file_name(designation: &str) -> String {
    designation.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-")
}

/// Why a choice makes no part.
pub fn failure(refusal: Refusal) -> Failure {
    let key = match &refusal {
        Refusal::Family(_) => "err_std_family",
        Refusal::Size(_) => "err_std_size",
        Refusal::Class(_) => "err_std_class",
        Refusal::Length { .. } => "err_std_length",
        Refusal::Value(_) => "err_std_value",
        Refusal::Shape(_) => "err_std_shape",
    };
    Failure {
        key,
        detail: Some(Detail::raw(refusal.to_string())),
    }
}

/// Where the part stands: its seat on the plane, its head along the normal.
fn placement(
    doc: &Document,
    built: &Build,
    data: &StandardPart,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Transform, Failure> {
    let find = |r: &Reference| resolve(doc, built, input, feature, r).map_err(Failure::from);
    let plane = data.plane.as_ref().map(&find).transpose()?;
    let axis = data.axis.as_ref().map(&find).transpose()?;
    let (origin, z) = seat(plane.as_ref(), axis.as_ref())?;
    let z = if data.reversed { -z } else { z };
    let x = match &plane {
        Some(Geometry::Plane(p)) => p.x,
        _ if z.x.abs() < 0.9 => (DVec3::X - z * z.x).normalize(),
        _ => (DVec3::Y - z * z.y).normalize(),
    };
    let frame = DMat3::from_cols(x, z.cross(x), z) * DMat3::from_rotation_z(data.turn);
    Transform::from_parts(frame, origin).ok_or_else(|| "err_std_plane".into())
}

/// The point the part sits on and the direction of its head.
fn seat(plane: Option<&Geometry>, axis: Option<&Geometry>) -> Result<(DVec3, DVec3), Failure> {
    let plane = match plane {
        None => None,
        Some(Geometry::Plane(p)) => Some((p.origin, p.normal())),
        Some(_) => return Err("err_std_plane".into()),
    };
    let foot = |(origin, z): (DVec3, DVec3), p: DVec3| (p - z * (p - origin).dot(z), z);
    let ground = plane.unwrap_or((DVec3::ZERO, DVec3::Z));
    let Some(axis) = axis else {
        return Ok(foot(ground, DVec3::ZERO));
    };
    if let Some(p) = axis.point() {
        return Ok(foot(ground, p));
    }
    let (through, dir) = axis.axis().ok_or("err_std_axis")?;
    let Some((origin, z)) = plane else {
        return Ok((through, dir));
    };
    let slope = dir.dot(z);
    if slope.abs() < LEAST_SLOPE {
        return Err("err_std_axis_flat".into());
    }
    Ok((through + dir * ((origin - through).dot(z) / slope), z))
}
