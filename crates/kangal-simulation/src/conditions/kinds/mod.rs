// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of all kinds of condition, one file per physics. A new kind is
//! one entry. Design note: docs/design/analysis-conditions.md.

mod mechanical_loads;
mod mechanical_restraints;
mod thermal;

use super::{
    DirectionNeed, Holds, KindSpec, Physics, PointNeed, Quantity, Role, SupportNeed, Symbol,
};
use super::{ValueSpec, Variable, Zero};

/// What an entry starts from: a mechanical load without values.
const LOAD: KindSpec = KindSpec {
    id: "",
    name: "",
    physics: Physics::Mechanical,
    role: Role::Load,
    supports: &[],
    support_need: SupportNeed::Some,
    shapes: &[],
    values: &[],
    choices: &[],
    direction: DirectionNeed::No,
    point: PointNeed::No,
    axis_system: false,
    holds: Holds::Nothing,
    adds: true,
    alone: false,
    symbol: Symbol::Arrow,
    help: "",
};

/// Time for a transient study, frequency for a response study.
const TIME: &[Variable] = &[Variable::Time, Variable::Frequency];
const TIME_PLACE: &[Variable] = &[
    Variable::Time,
    Variable::Frequency,
    Variable::X,
    Variable::Y,
    Variable::Z,
];

/// A coordinate of the point of a condition.
const fn coordinate(key: &'static str, label: &'static str) -> ValueSpec {
    ValueSpec::new(
        key,
        label,
        Quantity::Length,
        "Coordinate in the axis system.",
    )
    .zero(Zero::Fine)
}

const PLACE: [ValueSpec; 3] = [
    coordinate("x", "X"),
    coordinate("y", "Y"),
    coordinate("z", "Z"),
];

/// Every kind, restraints before loads, in the order of the ribbon.
pub fn all_kinds() -> impl Iterator<Item = &'static KindSpec> {
    mechanical_restraints::KINDS
        .iter()
        .chain(mechanical_loads::KINDS)
        .chain(thermal::KINDS)
}

/// The kinds a study of one physics offers.
pub fn kinds_of(physics: Physics) -> impl Iterator<Item = &'static KindSpec> {
    all_kinds().filter(move |k| k.physics == physics)
}

/// The entry of an id.
pub fn kind(id: &str) -> Option<&'static KindSpec> {
    all_kinds().find(|k| k.id == id)
}
