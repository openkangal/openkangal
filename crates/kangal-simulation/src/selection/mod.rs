// SPDX-License-Identifier: AGPL-3.0-or-later
//! Named selections: a set of bodies, faces, edges or vertices that keeps its
//! name and is used by several conditions, local mesh sizes or connections.
//! Design note: docs/design/analysis-conditions.md.
//!
//! The members are opaque text ids of the host (persistent names of the part)
//! and rules the host answers. Nothing here knows geometry.

mod entity;
mod items;
mod resolve;
mod rule;
mod set;

#[cfg(test)]
mod selection_tests;

pub(crate) use entity::add_new;
pub use entity::{EntityKind, EntityRef};
pub use items::{Item, ItemError, ItemSet};
pub use resolve::{find, follow_all, Followed, Resolved, SelectionHost, SelectionProblem};
pub use rule::{fits, Rule, RuleProblem, SurfaceShape, Test};
pub use set::{NamedSelection, OnLoss, SelectionId, SelectionSet};
