// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conditions: the restraints, loads and masses of a study of any physics.
//! Design note: docs/design/analysis-conditions.md.
//!
//! A [`Condition`] is data: a kind, what it stands on, values, a direction.
//! What a kind accepts stands in a table (`kinds/`), so a new kind is one
//! entry there, and the checks, summaries and files need no change.

mod check;
mod condition;
mod conflict;
mod direction;
mod finding;
mod host;
mod kind;
mod kinds;
mod quantity;
mod set;
mod summary;
mod table;
mod value;

#[cfg(test)]
pub(crate) mod test_model;

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod conflict_tests;
#[cfg(test)]
mod kind_tests;
#[cfg(test)]
mod set_tests;
#[cfg(test)]
mod value_tests;

pub use check::{check_condition, check_set, resolve_supports, Supports};
pub use condition::{Condition, ConditionId, Support, FREE, HELD};
pub use direction::{Direction, DirectionError, Reference};
pub use finding::{Finding, Reason, Severity};
pub use host::{Frame, Host};
pub use kind::{
    ChoiceSpec, DirectionNeed, Holds, KindSpec, Physics, PointNeed, Role, SupportNeed, Symbol,
    ValueSpec, Zero,
};
pub use kinds::{all_kinds, kind, kinds_of};
pub use quantity::{Quantity, Unit};
pub use set::ConditionSet;
pub use summary::{number, report_rows, summary, tree_line};
pub use table::{Interpolation, Outside, Table, TableProblem, Variable};
pub use value::{Point, Value, ValueError};
