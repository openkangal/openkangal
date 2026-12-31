// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a kind of study declares (docs/design/study-frame.md, "Kinds"):
//! the conditions and feeds it accepts, what is missing, what its stamp
//! reads and the fields it gives. The rest of the crate asks through
//! [`StudyKind`] only.

use crate::feeds::{self, FeedRule};
use crate::items::{Condition, Study};
use crate::state::Missing;
use serde_json::Value;

/// Names of material values, as [`crate::MaterialNow`] holds them. SI
/// except stress (MPa); density in kg/m³.
pub mod property {
    /// MPa.
    pub const YOUNG_MODULUS: &str = "young_modulus";
    pub const POISSON_RATIO: &str = "poisson_ratio";
    /// kg/m³.
    pub const DENSITY: &str = "density";
    /// 1/K.
    pub const THERMAL_EXPANSION: &str = "thermal_expansion";
}

/// What a condition does in a study.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Restraint,
    Load,
    Mass,
}

/// A kind of condition a study accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConditionRule {
    /// The [`Condition::kind`].
    pub key: &'static str,
    pub role: Role,
    /// It stands on something; an acceleration does not.
    pub on_support: bool,
    /// The values without which it says nothing.
    pub values: &'static [&'static str],
    /// The material values it brings into the computation.
    pub properties: &'static [&'static str],
}

/// Where the values of a field stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldPlace {
    Node,
    Element,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldShape {
    Scalar,
    Vector,
    /// Six components: xx yy zz yz xz xy.
    Tensor,
}

/// What the steps of a field are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// One result.
    Single,
    Mode,
    Time,
}

/// A field a kind of study gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldInfo {
    pub name: &'static str,
    /// `mm`, `MPa`; empty for a field without a unit.
    pub unit: &'static str,
    pub place: FieldPlace,
    pub shape: FieldShape,
    pub axis: Axis,
}

/// What the stamp of a study holds besides its mesh, conditions and feeds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reads {
    /// Names of material values.
    pub properties: Vec<&'static str>,
    /// Options with the value they have now: a default that is written
    /// out changes nothing.
    pub options: Vec<(&'static str, Value)>,
}

/// A kind of study. One file implements it (`kinds/`).
pub trait StudyKind: Sync {
    /// Its name in files ([`Study::kind`]).
    fn key(&self) -> &'static str;

    /// `Static` of `Static.1`.
    fn base_name(&self) -> &'static str;

    /// The conditions it accepts.
    fn conditions(&self) -> &'static [ConditionRule];

    /// The feeds it accepts.
    fn feeds(&self) -> Vec<&'static FeedRule> {
        feeds::into_kind(self.key())
    }

    /// What only this kind misses in `study`. Shared items, supports,
    /// values of conditions, material values and inputs are looked at for
    /// every kind alike (`state.rs`).
    fn missing(&self, study: &Study) -> Vec<Missing>;

    /// What it reads of the material and the options for `study` as it is.
    fn reads(&self, study: &Study) -> Reads;

    /// Does `condition` of `study`, which is active, change its result?
    fn reads_condition(&self, _study: &Study, _condition: &Condition) -> bool {
        true
    }

    /// The fields it gives.
    fn fields(&self) -> &'static [FieldInfo];

    /// How many steps (modes) `study` is asked for.
    fn steps(&self, _study: &Study) -> usize {
        1
    }

    /// The rule of a kind of condition; `None`: not accepted.
    fn condition(&self, key: &str) -> Option<&'static ConditionRule> {
        self.conditions().iter().find(|c| c.key == key)
    }
}

/// The active conditions of `study` with their rules.
pub(crate) fn ruled<'a>(
    kind: &'a dyn StudyKind,
    study: &'a Study,
) -> impl Iterator<Item = (&'a Condition, &'static ConditionRule)> + 'a {
    study
        .active()
        .filter_map(move |c| Some((c, kind.condition(&c.kind)?)))
}

/// `always` and the material values the conditions of `study` bring in,
/// each once.
pub(crate) fn properties(
    kind: &dyn StudyKind,
    study: &Study,
    always: &[&'static str],
) -> Vec<&'static str> {
    let mut out = always.to_vec();
    for (_, rule) in ruled(kind, study) {
        out.extend(rule.properties);
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The kinds of study a program knows.
#[derive(Clone)]
pub struct Kinds(Vec<&'static dyn StudyKind>);

impl Default for Kinds {
    fn default() -> Self {
        Self::builtin()
    }
}

impl Kinds {
    /// The kinds of this crate.
    pub fn builtin() -> Kinds {
        Kinds(crate::kinds::BUILTIN.to_vec())
    }

    /// These and `kind`; one with the same key is replaced.
    pub fn with(mut self, kind: &'static dyn StudyKind) -> Kinds {
        self.0.retain(|k| k.key() != kind.key());
        self.0.push(kind);
        self
    }

    pub fn get(&self, key: &str) -> Option<&'static dyn StudyKind> {
        self.0.iter().copied().find(|k| k.key() == key)
    }

    pub fn all(&self) -> impl Iterator<Item = &'static dyn StudyKind> + '_ {
        self.0.iter().copied()
    }
}
