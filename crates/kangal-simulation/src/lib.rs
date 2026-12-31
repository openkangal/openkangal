// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of an analysis document (docs/design/study-frame.md): shared
//! items (geometry, material sets, meshes), the studies that use them, the
//! links by which one solution is an input of another study, the state of
//! each item and the order of a computation.
//!
//! Pure logic: it knows no part, no mesher and no solver. What the host
//! knows of the outside comes in as [`Known`]; what has to be computed goes
//! out as the [`Step`]s of a [`Plan`]. A kind of study is one file behind
//! [`StudyKind`]; nothing else here names a physics but the table of
//! feeds ([`feeds::RULES`]).

mod check;
mod compute;
pub mod conditions;
mod edit;
pub mod feeds;
mod graph;
mod items;
mod kind;
pub mod kinds;
mod plan;
pub mod selection;
pub mod stamp;
mod state;

pub use check::{check, Problem};
pub use compute::{run, FailedStep, Finished, Outcome, Report, Run, Skipped};
pub use edit::{InUse, MeshCopy, Uses};
pub use feeds::{Feed, FeedRule, Quantity, StepChoice};
pub use graph::{How, Use};
pub use items::{
    Analysis, Condition, Done, Geometry, ItemId, ItemKind, MaterialSet, Mesh, Position, Settings,
    Solution, Study, Support, View,
};
pub use kind::{
    property, Axis, ConditionRule, FieldInfo, FieldPlace, FieldShape, Kinds, Reads, Role, StudyKind,
};
pub use plan::{plan, Input, Plan, Refusal, Refused, Step, StepKind, Targets};
pub use state::{Failure, Failures, GeometryNow, Known, MaterialNow, Missing, States, Status, Why};

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod compute_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod items_tests;
#[cfg(test)]
mod recompute_tests;
#[cfg(test)]
mod state_tests;
