// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volute (Part Design, docs/design/volute.md): the room that collects the
//! flow around a radial wheel, or the housing around that room. The shape is
//! made by `kangal_turbo::volute`; here it is placed in the part, takes over the
//! end of a Bladed Wheel, and its faces are named (`Side`, with the numbers
//! of [`kangal_turbo::volute::face`]).

use crate::bladed_wheel::{wheel_of, Stand};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use kangal_turbo::duty::leaving;
use kangal_turbo::volute::{fluid, housing, VoluteSpec};
use kangal_turbo::wheel::WheelError;
use kangal_turbo::WheelKind;
use serde::{Deserialize, Serialize};

/// The shapes, for the dialog.
pub use kangal_turbo::volute as shapes;

/// What the feature makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoluteResult {
    /// The wall around the flow, open at both ends.
    #[default]
    Housing,
    /// The room of the flow.
    Fluid,
}

impl VoluteResult {
    pub const ALL: [VoluteResult; 2] = [VoluteResult::Housing, VoluteResult::Fluid];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Volute {
    pub spec: VoluteSpec,
    #[serde(default)]
    pub result: VoluteResult,
    /// Thickness of the housing, mm.
    pub wall: f64,
    /// The Bladed Wheel whose flow it collects: inlet, width, place and
    /// sense of rotation are taken from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<FeatureId>,
    /// Where it stands, as [`crate::bladed_wheel::BladedWheel`]; without
    /// either with its wheel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Reference>,
    #[serde(default)]
    pub reversed: bool,
}

impl Default for Volute {
    fn default() -> Volute {
        Volute {
            spec: VoluteSpec::default(),
            result: VoluteResult::Housing,
            wall: 3.0,
            of: None,
            plane: None,
            center: None,
            reversed: false,
        }
    }
}

impl Volute {
    /// Features it is made from.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.plane.iter().chain(&self.center);
        self.of.into_iter().chain(picked.flat_map(|r| r.features()))
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.plane.iter_mut().chain(&mut self.center)
    }
}

/// The dimensions with those of the wheel it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Followed {
    pub spec: VoluteSpec,
    /// The flow angle, too, comes from the wheel.
    pub angle: bool,
}

/// The dimensions the feature stands for.
pub fn definition(
    doc: &Document,
    data: &Volute,
    feature: Option<FeatureId>,
) -> Result<Followed, Failure> {
    let mut spec = data.spec.clone();
    let Some(of) = data.of else {
        return Ok(Followed { spec, angle: false });
    };
    let wheel = wheel_of(doc, of, feature)?;
    spec.follow(&wheel.spec).map_err(|_| "err_vo_wheel")?;
    let flow = wheel.duty.and_then(|d| leaving(&d, &wheel.spec));
    if let Some(angle) = flow {
        spec.flow_angle = angle;
    }
    let angle = flow.is_some() || wheel.spec.kind == WheelKind::Diffuser;
    Ok(Followed { spec, angle })
}

/// The solid the feature adds to its body.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &Volute,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let spec = definition(doc, data, feature)?.spec;
    let own = Stand {
        plane: data.plane.as_ref(),
        center: data.center.as_ref(),
        reversed: data.reversed,
    };
    let stand = match data.of {
        Some(of) if own.plane.is_none() && own.center.is_none() => {
            let with = doc.feature(of).and_then(|f| f.kind.bladed_wheel());
            with.map_or(own, Stand::of)
        }
        _ => own,
    };
    let place = stand.placement(doc, built, feature, input)?;
    let made = match data.result {
        VoluteResult::Fluid => fluid(&spec),
        VoluteResult::Housing => housing(&spec, data.wall),
    }
    .map_err(failure)?;
    let me = feature.unwrap_or(FeatureId(0));
    let name = |n: &u32| FaceName::new(me, Role::Side, ElementId(*n), 0);
    let faces = made.faces.iter().map(name).collect();
    Ok(Body::new(made.solid.transformed(&place), faces))
}

fn failure(e: WheelError) -> Failure {
    let key = match &e {
        WheelError::BadValue("inlet" | "slit" | "base") => "err_vo_inlet",
        WheelError::BadValue("flow_angle" | "mean_speed") => "err_vo_flow",
        WheelError::BadValue("flank") => "err_vo_flank",
        WheelError::BadValue("tongue") => "err_vo_tongue",
        WheelError::BadValue("outlet") => "err_vo_outlet",
        WheelError::BadValue("wall") => "err_vo_wall",
        _ => {
            return Failure {
                key: "err_vo_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}
