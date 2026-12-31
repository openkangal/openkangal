// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed Wheel (Part Design, docs/design/bladed-wheel.md): a turned hub
//! with a crown of blades and their root fillets, or what surrounds them,
//! the passage of the fluid and the housing. The shape is made by
//! `kangal_turbo`; here it is placed in the part and its faces are named.
//!
//! Names: `Side` for the faces of the turned bodies and of the blades,
//! `Fillet` for the root fillets. The element says which one ([`element`]);
//! a blade keeps its number when splitters come or go, so a hole drilled in
//! the hub or a fillet on a blade finds its face again.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use crate::transformation::{resolve, Geometry};
use glam::{DMat3, DVec3};
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;
use kangal_turbo::running::Running;
use kangal_turbo::wheel::{Band, BladeFace, PassageFace, TurnedFace, WheelError, WheelFace};
use kangal_turbo::{Duty, WheelKind, WheelSpec};
use serde::{Deserialize, Serialize};

/// The sizing and the shapes, for the dialog.
pub use kangal_turbo as turbo;

/// What the feature makes of the wheel's definition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WheelResult {
    #[default]
    Wheel,
    /// The fluid between two blades, one sector.
    Passage,
    /// The housing around the blades.
    Casing,
}

impl WheelResult {
    pub const ALL: [WheelResult; 3] = [
        WheelResult::Wheel,
        WheelResult::Passage,
        WheelResult::Casing,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BladedWheel {
    pub spec: WheelSpec,
    /// What the wheel was sized for, kept for the next change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duty: Option<Duty>,
    /// The running state the tip clearance of `spec` was found from, kept for
    /// the next change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<Running>,
    #[serde(default)]
    pub result: WheelResult,
    /// Thickness of the housing's wall, mm.
    #[serde(default = "default_wall")]
    pub wall: f64,
    /// The definition of another Bladed Wheel instead of `spec`: the
    /// passage or the housing of that wheel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<FeatureId>,
    /// The plane the back of the wheel stands on; the part's XY plane
    /// without one. The axis is its normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    /// A point the axis passes through; without one, the point of the
    /// plane closest to the part's origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Reference>,
    /// The front looks the other way.
    #[serde(default)]
    pub reversed: bool,
}

fn default_wall() -> f64 {
    2.0
}

impl BladedWheel {
    pub fn new(kind: WheelKind) -> BladedWheel {
        BladedWheel {
            spec: WheelSpec::preset(kind),
            duty: None,
            running: None,
            result: WheelResult::Wheel,
            wall: default_wall(),
            of: None,
            plane: None,
            center: None,
            reversed: false,
        }
    }

    /// Features it is made from.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.plane.iter().chain(&self.center);
        self.of.into_iter().chain(picked.flat_map(|r| r.features()))
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.plane.iter_mut().chain(&mut self.center)
    }
}

/// The definition the feature stands for: its own, or that of the wheel it
/// refers to.
pub fn definition<'a>(
    doc: &'a Document,
    data: &'a BladedWheel,
    feature: Option<FeatureId>,
) -> Result<&'a WheelSpec, Failure> {
    match data.of {
        Some(of) => wheel_of(doc, of, feature).map(|w| &w.spec),
        None => Ok(&data.spec),
    }
}

/// The wheel whose own definition the Bladed Wheel `of` has, for the use of
/// `feature`.
pub fn wheel_of(
    doc: &Document,
    of: FeatureId,
    feature: Option<FeatureId>,
) -> Result<&BladedWheel, Failure> {
    if feature.is_some_and(|me| me == of || doc.is_downstream(of, me)) {
        return Err("err_ref_later".into());
    }
    let mut at = of;
    // A wheel may itself refer to another one; the tree has no cycles.
    loop {
        let wheel = doc.feature(at).and_then(|f| f.kind.bladed_wheel());
        let wheel = wheel.ok_or("err_bw_of")?;
        match wheel.of {
            Some(next) if next != at => at = next,
            _ => return Ok(wheel),
        }
    }
}

/// The dimensions what is made of the wheel has: those of its definition, or
/// cold ones where they are those of the running state. The passage is always
/// that of the running wheel.
fn made_with(
    doc: &Document,
    data: &BladedWheel,
    feature: Option<FeatureId>,
) -> Result<WheelSpec, Failure> {
    let wheel = match data.of {
        Some(of) => wheel_of(doc, of, feature)?,
        None => data,
    };
    let spec = &wheel.spec;
    Ok(match (&wheel.running, data.result) {
        (Some(r), WheelResult::Wheel) => r.wheel_made(spec),
        (Some(r), WheelResult::Casing) => r.housing_made(spec),
        _ => spec.clone(),
    })
}

/// The solid the feature adds to its body.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &BladedWheel,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let spec = &made_with(doc, data, feature)?;
    let place = Stand::of(data).placement(doc, built, feature, input)?;
    let made = match data.result {
        WheelResult::Wheel => kangal_turbo::spec::build(spec),
        WheelResult::Passage => kangal_turbo::spec::passage(spec),
        WheelResult::Casing => kangal_turbo::spec::casing(spec, data.wall),
    }
    .map_err(failure)?;
    let me = feature.unwrap_or(FeatureId(0));
    let faces = made.faces.iter().map(|f| name(me, f)).collect();
    Ok(Body::new(made.solid.transformed(&place), faces))
}

/// The wheel in triangles, at once and without its fillets: what the dialog
/// shows while values change.
pub fn draft(
    doc: &Document,
    built: &Build,
    data: &BladedWheel,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Mesh, Failure> {
    let spec = &made_with(doc, data, feature)?;
    let place = Stand::of(data).placement(doc, built, feature, input)?;
    let mut mesh = kangal_turbo::spec::draft(spec).map_err(failure)?;
    for t in &mut mesh.tris {
        t.p = t.p.map(|p| place.point(p));
        t.normal = place.direction(t.normal);
    }
    for e in &mut mesh.edges {
        *e = e.map(|p| place.point(p));
    }
    Ok(mesh)
}

/// Where a wheel, or what surrounds one, stands: its back on the plane, its
/// front along the normal.
#[derive(Clone, Copy)]
pub(crate) struct Stand<'a> {
    pub plane: Option<&'a Reference>,
    pub center: Option<&'a Reference>,
    pub reversed: bool,
}

impl<'a> Stand<'a> {
    pub fn of(wheel: &'a BladedWheel) -> Stand<'a> {
        Stand {
            plane: wheel.plane.as_ref(),
            center: wheel.center.as_ref(),
            reversed: wheel.reversed,
        }
    }

    pub fn placement(
        &self,
        doc: &Document,
        built: &Build,
        feature: Option<FeatureId>,
        input: Option<&Body>,
    ) -> Result<Transform, Failure> {
        let find = |r: &Reference| resolve(doc, built, input, feature, r).map_err(Failure::from);
        let (origin, x, z) = match self.plane {
            None => (DVec3::ZERO, DVec3::X, DVec3::Z),
            Some(r) => match find(r)? {
                Geometry::Plane(p) => (p.origin, p.x, p.normal()),
                _ => return Err("err_bw_plane".into()),
            },
        };
        let through = match self.center {
            None => DVec3::ZERO,
            Some(r) => find(r)?.point().ok_or("err_bw_center")?,
        };
        let foot = through - z * (through - origin).dot(z);
        let z = if self.reversed { -z } else { z };
        let turn = DMat3::from_cols(x, z.cross(x), z);
        Transform::from_parts(turn, foot).ok_or_else(|| "err_bw_plane".into())
    }
}

/// Faces of the hub, of the ring, of the passage, of the blades: each in
/// its own range.
const RING: u32 = 100;
const PASSAGE: u32 = 200;
const BLADES: u32 = 1000;
/// Numbers one full blade and its splitter take.
const PER_BLADE: u32 = 40;

fn element(face: &WheelFace) -> u32 {
    let turned = |f: TurnedFace| match f {
        TurnedFace::Wall => 1,
        TurnedFace::Outline(i) => 2 + i as u32,
    };
    match *face {
        WheelFace::Hub(f) => turned(f),
        WheelFace::Ring(f) => RING + turned(f),
        WheelFace::Passage(f) => {
            PASSAGE
                + match f {
                    PassageFace::Hub => 1,
                    PassageFace::Casing => 2,
                    PassageFace::Front => 3,
                    PassageFace::Back => 4,
                    PassageFace::Side => 5,
                    PassageFace::OtherSide => 6,
                }
        }
        WheelFace::Blade {
            row,
            index,
            face,
            band,
        } => {
            let part = match face {
                BladeFace::Plus => 1,
                BladeFace::Minus => 2,
                BladeFace::Leading => 3,
                BladeFace::Trailing => 4,
                BladeFace::Tip => 5,
            };
            let level = if band == Band::RingFillet { 10 } else { 0 };
            BLADES + index as u32 * PER_BLADE + row as u32 * (PER_BLADE / 2) + level + part
        }
    }
}

fn name(feature: FeatureId, face: &WheelFace) -> FaceName {
    let role = match face {
        WheelFace::Blade {
            band: Band::HubFillet | Band::RingFillet,
            ..
        } => Role::Fillet,
        _ => Role::Side,
    };
    FaceName::new(feature, role, ElementId(element(face)), 0)
}

fn failure(e: WheelError) -> Failure {
    let key = match &e {
        WheelError::BadValue(name) => value_error(name),
        WheelError::Fillet => "err_bw_fillet",
        WheelError::Tip => "err_bw_tip",
        WheelError::OverEdge => "err_bw_over_edge",
        WheelError::BladesTouch => "err_bw_blades_touch",
        WheelError::Noses => "err_bw_noses",
        WheelError::Outline(_) | WheelError::Joining(_) | WheelError::Invalid(_) => {
            return Failure {
                key: "err_bw_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// The message about a value out of its range.
fn value_error(name: &str) -> &'static str {
    match name {
        "front_hub" | "front_tip" | "back_hub" | "back_tip" => "err_bw_diameters",
        "plates" => "err_bw_plates",
        "width" | "length" | "chords" => "err_bw_lengths",
        "thickness" | "edges" | "thickest_at" | "nose" => "err_bw_thickness",
        "angles" | "lean" | "loading" => "err_bw_angles",
        "load" => "err_bw_load",
        "hand_line" => "err_bw_hand_line",
        "hand_angle" => "err_bw_hand_angle",
        "hand_thickness" => "err_bw_hand_thickness",
        "blades" | "splitters" => "err_bw_blades",
        "bore" => "err_bw_bore",
        "wall" | "ring" => "err_bw_wall",
        _ => "err_bw_value",
    }
}
