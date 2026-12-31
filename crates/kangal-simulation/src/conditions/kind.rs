// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the table says about a kind of condition.
//! Design note: docs/design/analysis-conditions.md.

use super::{Quantity, Variable};
use crate::selection::{EntityKind, SurfaceShape};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Physics {
    Mechanical,
    Thermal,
}

/// The group in the ribbon and the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Prescribes the unknown itself: a displacement, a temperature.
    Restraint,
    /// Drives the unknown: a force, a heat flow.
    Load,
    /// Adds mass without stiffness.
    Mass,
    /// The state a computation over time starts from.
    Start,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportNeed {
    /// At least one entity.
    Some,
    /// Nothing picked means the whole model.
    WholeOrSome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectionNeed {
    No,
    /// By components or a reference.
    Fixed,
    /// Those, or normal to the face.
    FixedOrNormal,
}

/// Whether the values `x`, `y`, `z` give a place in the axis system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointNeed {
    No,
    /// A place of its own.
    Place,
    /// A place the axis runs through. Without values the point of the element
    /// that gives the direction counts, else the origin.
    OnAxis,
}

/// What a kind prescribes on its support; the checks for contradictions read
/// only this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Nothing,
    /// Every motion, at zero.
    All,
    /// The motion square to the face, at zero.
    Normal,
    /// The motions along the axes whose choice is [`super::HELD`], at zero.
    Chosen([&'static str; 3]),
    /// The motions along the axes whose value is given, at that value.
    Given([&'static str; 3]),
    /// The motion of a cylinder face across its axis, and along or around it.
    Cylinder {
        along: bool,
        around: bool,
    },
    /// The motion of the centre; turning is free.
    Centre,
    /// The six rigid motions of the body, without any reaction.
    RigidMotions,
    /// Nothing at a fixed value, but these stiffnesses resist.
    Springs(&'static [&'static str]),
    /// The unknown of the study, at the value with this key.
    Field(&'static str),
}

/// What a value of zero means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zero {
    Fine,
    /// The value adds nothing. When all such values of a condition are zero,
    /// it does nothing: a warning.
    Useless,
    /// The condition has no meaning: an error.
    Refused,
}

/// One value of a kind.
#[derive(Clone, Copy, Debug)]
pub struct ValueSpec {
    /// Name in files and scripts.
    pub key: &'static str,
    pub label: &'static str,
    pub quantity: Quantity,
    pub required: bool,
    /// Used when the value is not given: number and unit.
    pub default: Option<(f64, &'static str)>,
    pub zero: Zero,
    pub negative: bool,
    /// What a table of this value may run over.
    pub over: &'static [Variable],
    /// The value counts only while a choice has this option.
    pub when: Option<(&'static str, &'static str)>,
    /// What the sign, or the value, means.
    pub help: &'static str,
}

impl ValueSpec {
    /// A required value of any sign, where zero is useless.
    pub(super) const fn new(
        key: &'static str,
        label: &'static str,
        quantity: Quantity,
        help: &'static str,
    ) -> Self {
        Self {
            key,
            label,
            quantity,
            required: true,
            default: None,
            zero: Zero::Useless,
            negative: true,
            over: &[],
            when: None,
            help,
        }
    }

    pub(super) const fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    pub(super) const fn default(mut self, value: f64, unit: &'static str) -> Self {
        self.default = Some((value, unit));
        self.required = false;
        self
    }

    pub(super) const fn zero(mut self, zero: Zero) -> Self {
        self.zero = zero;
        self
    }

    /// Zero or more.
    pub(super) const fn not_negative(mut self) -> Self {
        self.negative = false;
        self
    }

    pub(super) const fn over(mut self, over: &'static [Variable]) -> Self {
        self.over = over;
        self
    }

    pub(super) const fn when(mut self, choice: &'static str, option: &'static str) -> Self {
        self.when = Some((choice, option));
        self
    }
}

/// One choice of a kind; the first option counts when none is stored.
#[derive(Clone, Copy, Debug)]
pub struct ChoiceSpec {
    pub key: &'static str,
    pub label: &'static str,
    /// Name in files, and text for the user.
    pub options: &'static [(&'static str, &'static str)],
}

/// What the view draws on the support.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Symbol {
    Clamp,
    /// Triangles on rollers, square to the face.
    Rollers,
    /// Small wedges along the held axes.
    Wedges,
    Hinge,
    Ball,
    Spring,
    /// Three points for six motions.
    ThreePoints,
    /// Arrows with a flag, for a prescribed motion.
    FlaggedArrow,
    /// One arrow per support, along the direction.
    Arrow,
    /// Many arrows over the face.
    ArrowField,
    /// Arrows growing with the depth.
    ArrowRamp,
    CurvedArrow,
    /// One large arrow at the centre of the bodies.
    BodyArrow,
    /// Arrow with a line to a far point.
    LinkedArrow,
    /// Two arrows towards each other along an axis.
    Preload,
    MassPoint,
    MassField,
    Thermometer,
    /// Wavy arrows, for heat through a face.
    HeatArrows,
    /// Wavy lines beside the face, for a fluid.
    Fluid,
    Flame,
}

/// A row of the table.
#[derive(Clone, Copy, Debug)]
pub struct KindSpec {
    /// Name in files and scripts; never changes.
    pub id: &'static str,
    pub name: &'static str,
    pub physics: Physics,
    pub role: Role,
    pub supports: &'static [EntityKind],
    pub support_need: SupportNeed,
    /// The face shapes it works on; empty: any.
    pub shapes: &'static [SurfaceShape],
    pub values: &'static [ValueSpec],
    pub choices: &'static [ChoiceSpec],
    pub direction: DirectionNeed,
    pub point: PointNeed,
    /// Whether an axis system can be given; the axes of the model count
    /// otherwise.
    pub axis_system: bool,
    pub holds: Holds,
    /// Whether two of this kind on one support add up. If not, the second is
    /// refused.
    pub adds: bool,
    /// Whether no other restraint may stand beside it.
    pub alone: bool,
    pub symbol: Symbol,
    pub help: &'static str,
}

impl KindSpec {
    pub fn value(&self, key: &str) -> Option<&'static ValueSpec> {
        self.values.iter().find(|v| v.key == key)
    }

    pub fn choice(&self, key: &str) -> Option<&'static ChoiceSpec> {
        self.choices.iter().find(|c| c.key == key)
    }
}
