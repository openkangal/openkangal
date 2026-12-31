// SPDX-License-Identifier: AGPL-3.0-or-later
//! The linear static study: displacement and stress under loads
//! (docs/design/study-frame.md, "Static").

use super::plain;
use crate::feeds::Quantity;
use crate::items::{Condition, Study};
use crate::kind::{
    properties, property, ruled, Axis, ConditionRule, FieldInfo, FieldPlace, FieldShape, Reads,
    Role, StudyKind,
};
use crate::state::Missing;
use serde_json::Value;

/// The temperature without thermal strain, K. Read, and needed, only when
/// a temperature acts.
const REFERENCE_TEMPERATURE: &str = "reference_temperature";

pub struct StaticStudy;

const CONDITIONS: &[ConditionRule] = &[
    plain("clamp", Role::Restraint, &[]),
    plain("surface_slider", Role::Restraint, &[]),
    plain("user_restraint", Role::Restraint, &["fixed"]),
    plain("cylinder_slider", Role::Restraint, &[]),
    plain("cylinder_pivot", Role::Restraint, &[]),
    plain("ball_joint", Role::Restraint, &[]),
    ConditionRule {
        on_support: false,
        ..plain("isostatic", Role::Restraint, &[])
    },
    plain("enforced_displacement", Role::Restraint, &["displacement"]),
    plain("elastic_support", Role::Restraint, &["stiffness"]),
    plain("pressure", Role::Load, &["pressure"]),
    plain(
        "hydrostatic_pressure",
        Role::Load,
        &["fluid_density", "level"],
    ),
    plain("distributed_force", Role::Load, &["force"]),
    plain("bearing_load", Role::Load, &["force"]),
    plain("point_force", Role::Load, &["force"]),
    plain("remote_force", Role::Load, &["force", "at"]),
    plain("moment", Role::Load, &["moment"]),
    plain("bolt_pretension", Role::Load, &["force"]),
    ConditionRule {
        on_support: false,
        properties: &[property::DENSITY],
        ..plain("acceleration", Role::Load, &["acceleration"])
    },
    ConditionRule {
        on_support: false,
        properties: &[property::DENSITY],
        ..plain("rotation", Role::Load, &["speed"])
    },
    ConditionRule {
        on_support: false,
        properties: &[property::THERMAL_EXPANSION],
        ..plain("temperature", Role::Load, &["temperature"])
    },
    plain("point_mass", Role::Mass, &["mass"]),
    plain("distributed_mass", Role::Mass, &["mass"]),
];

const fn field(name: &'static str, unit: &'static str, shape: FieldShape) -> FieldInfo {
    FieldInfo {
        name,
        unit,
        place: FieldPlace::Node,
        shape,
        axis: Axis::Single,
    }
}

const FIELDS: &[FieldInfo] = &[
    field("displacement", "mm", FieldShape::Vector),
    field("strain", "", FieldShape::Tensor),
    field("stress", "MPa", FieldShape::Tensor),
    field("von_mises", "MPa", FieldShape::Scalar),
];

/// Does a temperature act, by a load or from a thermal study?
fn is_heated(study: &Study) -> bool {
    study.active().any(|c| c.kind == "temperature")
        || study.feeds.iter().any(|f| f.what == Quantity::Temperature)
}

impl StudyKind for StaticStudy {
    fn key(&self) -> &'static str {
        "static"
    }

    fn base_name(&self) -> &'static str {
        "Static"
    }

    fn conditions(&self) -> &'static [ConditionRule] {
        CONDITIONS
    }

    fn missing(&self, study: &Study) -> Vec<Missing> {
        let mut out = Vec::new();
        if !ruled(self, study).any(|(_, r)| r.role == Role::Restraint) {
            out.push(Missing::Restraint);
        }
        let reference = study.options.get(REFERENCE_TEMPERATURE);
        if is_heated(study) && reference.and_then(Value::as_f64).is_none() {
            out.push(Missing::Option(REFERENCE_TEMPERATURE.into()));
        }
        out
    }

    fn reads(&self, study: &Study) -> Reads {
        let mut always = vec![property::YOUNG_MODULUS, property::POISSON_RATIO];
        let mut options = Vec::new();
        if is_heated(study) {
            always.push(property::THERMAL_EXPANSION);
            let value = study.options.get(REFERENCE_TEMPERATURE).cloned();
            options.push((REFERENCE_TEMPERATURE, value.unwrap_or_default()));
        }
        Reads {
            properties: properties(self, study, &always),
            options,
        }
    }

    /// A mass at rest loads nothing.
    fn reads_condition(&self, study: &Study, condition: &Condition) -> bool {
        let is_mass = (self.condition(&condition.kind)).is_some_and(|r| r.role == Role::Mass);
        !is_mass
            || study
                .active()
                .any(|c| matches!(c.kind.as_str(), "acceleration" | "rotation"))
    }

    fn fields(&self) -> &'static [FieldInfo] {
        FIELDS
    }
}
