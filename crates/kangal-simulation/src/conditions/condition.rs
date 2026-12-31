// SPDX-License-Identifier: AGPL-3.0-or-later
//! One condition of a study, as it is stored, and how a solver reads it.
//! Design note: docs/design/analysis-conditions.md.

use super::{
    kind, Direction, DirectionError, Frame, Host, KindSpec, Point, PointNeed, Reason, Reference,
    Value,
};
use super::{ValueError, ValueSpec};
use crate::selection::{EntityRef, SelectionId};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// Option of a motion that is held.
pub const HELD: &str = "held";
/// Option of a motion that is free.
pub const FREE: &str = "free";

/// Permanent number of a condition. Never used again after a delete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConditionId(pub u64);

impl From<u64> for ConditionId {
    fn from(n: u64) -> Self {
        ConditionId(n)
    }
}

impl From<ConditionId> for u64 {
    fn from(id: ConditionId) -> u64 {
        id.0
    }
}

/// What a condition stands on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Entity(EntityRef),
    Selection(SelectionId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub id: ConditionId,
    pub name: String,
    /// The id of an entry of the table. A text, so a file with a kind this
    /// program does not know opens, says so and keeps it.
    pub kind: String,
    /// Off: kept, drawn grey, not computed.
    #[serde(default = "yes")]
    pub on: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supports: Vec<Support>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub choices: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    /// Axes of components, points and tables; the model's when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_system: Option<Reference>,
}

fn yes() -> bool {
    true
}

impl Condition {
    pub fn new(id: ConditionId, name: &str, kind: &str) -> Self {
        Self {
            id,
            name: name.to_string(),
            kind: kind.to_string(),
            on: true,
            supports: Vec::new(),
            values: BTreeMap::new(),
            choices: BTreeMap::new(),
            direction: None,
            axis_system: None,
        }
    }

    /// The entry of the table; nothing for a kind of a newer program.
    pub fn spec(&self) -> Option<&'static KindSpec> {
        kind(&self.kind)
    }

    /// The option of a choice that counts: the stored one, else the first.
    pub fn choice(&self, key: &str) -> Option<&str> {
        let stored = self.choices.get(key).map(String::as_str);
        stored.or_else(|| self.spec()?.choice(key)?.options.first().map(|o| o.0))
    }

    /// Whether a value counts with the choices made. A dialog hides the others.
    pub fn uses(&self, spec: &ValueSpec) -> bool {
        spec.when
            .map_or(true, |(choice, option)| self.choice(choice) == Some(option))
    }

    /// The value that counts: the stored one, else the default of the kind.
    pub fn value_or_default(&self, spec: &ValueSpec) -> Option<Cow<'_, Value>> {
        if !self.uses(spec) {
            return None;
        }
        let stored = self.values.get(spec.key).map(Cow::Borrowed);
        stored.or_else(|| {
            spec.default
                .map(|(v, unit)| Cow::Owned(Value::constant(v, unit)))
        })
    }

    /// A value at a point, in base units. Nothing for an optional value that
    /// is not given or does not count.
    pub fn value_at(
        &self,
        key: &str,
        point: &Point,
        host: &dyn Host,
    ) -> Result<Option<f64>, Reason> {
        let kind = self
            .spec()
            .ok_or_else(|| Reason::UnknownKind(self.kind.clone()))?;
        let spec = kind
            .value(key)
            .ok_or_else(|| Reason::UnknownValue(key.to_string()))?;
        let Some(value) = self.value_or_default(spec) else {
            return match spec.required && self.uses(spec) {
                true => Err(Reason::MissingValue(spec.label)),
                false => Ok(None),
            };
        };
        let number = value.at(spec.quantity, point, host);
        number.map(Some).map_err(|error| Reason::Value {
            label: spec.label,
            error,
        })
    }

    /// The axis system of the condition, or the axes of the model.
    pub fn frame(&self, host: &dyn Host) -> Result<Frame, Reason> {
        match &self.axis_system {
            None => Ok(Frame::MODEL),
            Some(a) => host
                .frame(a)
                .ok_or_else(|| Reason::AxisSystemLost(a.shown().to_string())),
        }
    }

    /// The unit direction in the axes of the model. Nothing for a kind without
    /// a direction and for the normal of the face.
    pub fn unit_direction(&self, host: &dyn Host) -> Result<Option<[f64; 3]>, Reason> {
        match &self.direction {
            None => Ok(None),
            Some(d) => d.unit(&self.frame(host)?, host).map_err(Reason::Direction),
        }
    }

    /// The far point, or the point of the axis, in the axes of the model.
    /// Nothing for a kind without one.
    pub fn point(&self, host: &dyn Host) -> Result<Option<[f64; 3]>, Reason> {
        let need = self.spec().map_or(PointNeed::No, |s| s.point);
        if need == PointNeed::No {
            return Ok(None);
        }
        const KEYS: [&str; 3] = ["x", "y", "z"];
        if need == PointNeed::OnAxis && !KEYS.iter().any(|k| self.values.contains_key(*k)) {
            if let Some(Direction::Reference { reference, .. }) = &self.direction {
                if host.direction(reference).is_none() {
                    return Err(Reason::Direction(DirectionError::Lost(
                        reference.shown().to_string(),
                    )));
                }
                if let Some(p) = host.point(reference) {
                    return Ok(Some(p));
                }
            }
        }
        let mut p = [0.0; 3];
        for (slot, key) in p.iter_mut().zip(KEYS) {
            *slot = self.value_at(key, &Point::default(), host)?.unwrap_or(0.0);
        }
        Ok(Some(self.frame(host)?.place(p)))
    }

    /// Every number of a value, for checks.
    pub(super) fn numbers(
        &self,
        spec: &ValueSpec,
        host: &dyn Host,
    ) -> Option<Result<Vec<f64>, ValueError>> {
        self.value_or_default(spec)
            .map(|v| v.all(spec.quantity, host))
    }
}
