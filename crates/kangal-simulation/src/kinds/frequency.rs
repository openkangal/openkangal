// SPDX-License-Identifier: AGPL-3.0-or-later
//! The frequency study: the lowest natural frequencies and their shapes,
//! free or held, with or without the stress of a static study
//! (docs/design/study-frame.md, "Frequency").

use super::plain;
use crate::items::Study;
use crate::kind::{
    properties, property, Axis, ConditionRule, FieldInfo, FieldPlace, FieldShape, Reads, Role,
    StudyKind,
};
use crate::state::Missing;

/// The option: how many modes.
const MODES: &str = "modes";

/// The modes asked for when the study does not say.
pub const DEFAULT_MODES: usize = 10;

pub struct Frequency;

/// Loads do nothing to free vibration; their stress comes by a feed.
const CONDITIONS: &[ConditionRule] = &[
    plain("clamp", Role::Restraint, &[]),
    plain("surface_slider", Role::Restraint, &[]),
    plain("user_restraint", Role::Restraint, &["fixed"]),
    plain("cylinder_slider", Role::Restraint, &[]),
    plain("cylinder_pivot", Role::Restraint, &[]),
    plain("ball_joint", Role::Restraint, &[]),
    plain("elastic_support", Role::Restraint, &["stiffness"]),
    plain("point_mass", Role::Mass, &["mass"]),
    plain("distributed_mass", Role::Mass, &["mass"]),
];

const FIELDS: &[FieldInfo] = &[FieldInfo {
    // Its largest length is 1: a shape has no size.
    name: "mode_shape",
    unit: "",
    place: FieldPlace::Node,
    shape: FieldShape::Vector,
    axis: Axis::Mode,
}];

/// The modes asked for; `None` when the option is no whole number above 0.
fn modes(study: &Study) -> Option<usize> {
    match study.options.get(MODES) {
        None => Some(DEFAULT_MODES),
        Some(v) => (v.as_u64().filter(|n| *n > 0)).and_then(|n| n.try_into().ok()),
    }
}

impl StudyKind for Frequency {
    fn key(&self) -> &'static str {
        "frequency"
    }

    fn base_name(&self) -> &'static str {
        "Frequency"
    }

    fn conditions(&self) -> &'static [ConditionRule] {
        CONDITIONS
    }

    /// No restraint is needed: a free part vibrates too.
    fn missing(&self, study: &Study) -> Vec<Missing> {
        match modes(study) {
            Some(_) => Vec::new(),
            None => vec![Missing::Option(MODES.into())],
        }
    }

    fn reads(&self, study: &Study) -> Reads {
        let always = [
            property::YOUNG_MODULUS,
            property::POISSON_RATIO,
            property::DENSITY,
        ];
        Reads {
            properties: properties(self, study, &always),
            options: vec![(MODES, self.steps(study).into())],
        }
    }

    fn fields(&self) -> &'static [FieldInfo] {
        FIELDS
    }

    fn steps(&self, study: &Study) -> usize {
        modes(study).unwrap_or(0)
    }
}
