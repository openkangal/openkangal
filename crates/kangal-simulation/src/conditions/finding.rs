// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the checks say, each with a name of its own.
//! Design note: docs/design/analysis-conditions.md.

use super::{ConditionId, DirectionError, ValueError, Variable};
use crate::selection::{EntityKind, SelectionId, SelectionProblem, SurfaceShape};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The study can be computed; the user should look.
    Warning,
    /// The study is not computed.
    Error,
}

/// A reason and the condition it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub condition: ConditionId,
    pub reason: Reason,
}

/// Why a condition is wrong or doubtful. In the reasons about two conditions
/// `other` is the second one, and `on` names the shared support.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    UnknownKind(String),
    MissingSupport,
    /// Supports that no longer exist.
    SupportLost(Vec<String>),
    WrongSupport {
        support: String,
        kind: EntityKind,
    },
    WrongShape {
        support: String,
        shape: SurfaceShape,
    },
    SelectionMissing(SelectionId),
    Selection {
        name: String,
        problem: SelectionProblem,
    },
    MissingValue(&'static str),
    UnknownValue(String),
    /// Unit, table, formula or number.
    Value {
        label: &'static str,
        error: ValueError,
    },
    /// All values that could do something are zero.
    ZeroValue(&'static str),
    /// Zero makes no sense here.
    ZeroRefused(&'static str),
    NegativeValue(&'static str),
    BelowAbsoluteZero(&'static str),
    /// The value cannot change with this.
    WrongVariable {
        label: &'static str,
        over: Variable,
    },
    UnknownChoice {
        key: String,
        option: String,
    },
    MissingDirection,
    Direction(DirectionError),
    /// This kind, or this support, has no normal to follow.
    NoNormal,
    AxisSystemLost(String),
    /// A restraint that holds no motion.
    RestrainsNothing,
    Contradiction {
        other: String,
        on: String,
    },
    /// Two restraints whose values cannot be compared: other axes.
    MayContradict {
        other: String,
        on: String,
    },
    /// Only one of this kind can stand on a support.
    OnlyOne {
        other: String,
        on: String,
    },
    Redundant {
        other: String,
        on: String,
    },
    /// The load goes straight into the restraint.
    LoadOnHeld {
        other: String,
        on: String,
    },
    /// This restraint must be the only one.
    NotAlone {
        other: String,
    },
}

impl Reason {
    pub fn severity(&self) -> Severity {
        match self {
            Reason::ZeroValue(_)
            | Reason::MayContradict { .. }
            | Reason::Redundant { .. }
            | Reason::LoadOnHeld { .. } => Severity::Warning,
            Reason::Selection { problem, .. } if !problem.blocks() => Severity::Warning,
            _ => Severity::Error,
        }
    }

    /// A fixed name for scripts and tests.
    pub fn code(&self) -> &'static str {
        match self {
            Reason::UnknownKind(_) => "unknown_kind",
            Reason::MissingSupport => "missing_support",
            Reason::SupportLost(_) => "support_lost",
            Reason::WrongSupport { .. } => "wrong_support",
            Reason::WrongShape { .. } => "wrong_shape",
            Reason::SelectionMissing(_) => "selection_missing",
            Reason::Selection { .. } => "selection",
            Reason::MissingValue(_) => "missing_value",
            Reason::UnknownValue(_) => "unknown_value",
            Reason::Value { error, .. } => match error {
                ValueError::NotFinite => "not_a_number",
                ValueError::Unit { .. } => "unit",
                ValueError::Table(_) => "table",
                ValueError::Formula { .. } => "formula",
                ValueError::NotGiven(_) => "variable_not_given",
                ValueError::Outside { .. } => "outside_table",
            },
            Reason::ZeroValue(_) => "zero_value",
            Reason::ZeroRefused(_) => "zero_refused",
            Reason::NegativeValue(_) => "negative_value",
            Reason::BelowAbsoluteZero(_) => "below_absolute_zero",
            Reason::WrongVariable { .. } => "wrong_variable",
            Reason::UnknownChoice { .. } => "unknown_choice",
            Reason::MissingDirection => "missing_direction",
            Reason::Direction(DirectionError::NoLength) => "direction_without_length",
            Reason::Direction(DirectionError::Lost(_)) => "direction_lost",
            Reason::NoNormal => "no_normal",
            Reason::AxisSystemLost(_) => "axis_system_lost",
            Reason::RestrainsNothing => "restrains_nothing",
            Reason::Contradiction { .. } => "contradiction",
            Reason::MayContradict { .. } => "may_contradict",
            Reason::OnlyOne { .. } => "only_one",
            Reason::Redundant { .. } => "redundant",
            Reason::LoadOnHeld { .. } => "load_on_held",
            Reason::NotAlone { .. } => "not_alone",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::UnknownKind(k) => write!(f, "This program does not know the kind \"{k}\"."),
            Reason::MissingSupport => write!(f, "Select what it stands on."),
            Reason::SupportLost(l) => write!(f, "No longer in the model: {}.", l.join(", ")),
            Reason::WrongSupport { support, kind } => {
                write!(
                    f,
                    "It cannot stand on {support}, which is of the kind {}.",
                    kind.word()
                )
            }
            Reason::WrongShape { support, shape } => {
                write!(
                    f,
                    "It cannot stand on {support}, whose shape is {}.",
                    shape.word()
                )
            }
            Reason::SelectionMissing(id) => {
                write!(f, "The named selection {} no longer exists.", id.0)
            }
            Reason::Selection { name, problem } => write!(f, "Selection {name}: {problem}."),
            Reason::MissingValue(label) => write!(f, "{label} is missing."),
            Reason::UnknownValue(key) => write!(f, "This kind has no value \"{key}\"."),
            Reason::Value { label, error } => write!(f, "{label}: {error}."),
            Reason::ZeroValue(label) => write!(f, "{label} is zero, so it does nothing."),
            Reason::ZeroRefused(label) => write!(f, "{label} must not be zero."),
            Reason::NegativeValue(label) => write!(f, "{label} must not be negative."),
            Reason::BelowAbsoluteZero(label) => write!(f, "{label} is below absolute zero."),
            Reason::WrongVariable { label, over } => {
                write!(f, "{label} cannot change with {}.", over.word())
            }
            Reason::UnknownChoice { key, option } => {
                write!(f, "The choice \"{key}\" has no option \"{option}\".")
            }
            Reason::MissingDirection => write!(f, "Give a direction."),
            Reason::Direction(e) => {
                let text = e.to_string();
                let mut letters = text.chars();
                let first = letters
                    .next()
                    .map(|c| c.to_ascii_uppercase())
                    .unwrap_or_default();
                write!(f, "{first}{}.", letters.as_str())
            }
            Reason::NoNormal => write!(
                f,
                "The direction cannot follow the normal here; give a fixed one."
            ),
            Reason::AxisSystemLost(l) => {
                write!(f, "The axis system {l} is no longer in the model.")
            }
            Reason::RestrainsNothing => write!(f, "It holds no motion; choose at least one."),
            Reason::Contradiction { other, on } => write!(f, "It contradicts {other} on {on}."),
            Reason::MayContradict { other, on } => {
                write!(
                    f,
                    "It may contradict {other} on {on}: they hold different directions."
                )
            }
            Reason::OnlyOne { other, on } => {
                write!(f, "{other} already stands on {on}; only one can.")
            }
            Reason::Redundant { other, on } => write!(f, "{other} already holds {on}."),
            Reason::LoadOnHeld { other, on } => {
                write!(
                    f,
                    "{other} holds {on} completely, so this goes straight into the restraint."
                )
            }
            Reason::NotAlone { other } => {
                write!(f, "It must be the only restraint, but there is {other}.")
            }
        }
    }
}
