// SPDX-License-Identifier: AGPL-3.0-or-later
//! The OpenKangal vault core (docs/design/vault.md): a content-addressed object store, items with
//! revisions and iterations, locks, the lifecycle (In Work, Frozen, Released,
//! Obsolete), where-used and impact, and a semantic diff of two documents.
//!
//! No I/O and no clock: a [`VaultStore`] keeps the text, the caller passes the
//! actor and the time. Stores live elsewhere (a folder in `kangal-mcp`, the
//! browser's file system in the web front end); [`MemoryStore`] is here for
//! tests and for a vault that lives as long as the program.

pub mod content_hash;
pub mod revision;

mod baseline;
mod change;
mod diff;
mod layout;
mod model;
mod paper;
mod search;
mod store;
mod text;
mod vault;
mod verify;

pub use baseline::{Baseline, BaselineEntry};
pub use change::{Affected, ChangeOrder, ChangeState, Step};
pub use diff::{compare, Change, ChangeKind};
pub use model::{
    Actor, Ctx, Error, Event, Item, Iteration, Lock, Pin, Revision, Rule, Settings, State,
};
pub use paper::Paper;
pub use search::Query;
pub use store::{MemoryStore, VaultStore};
pub use text::{is_plain_id, summarize, Summary};
pub use vault::{
    Blocker, CheckIn, CheckOut, ImpactRow, Moved, Revised, Status, Stored, Use, Vault,
};
pub use verify::Fault;

#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod tests;
