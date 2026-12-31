// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a solution was computed from, one by one
//! (docs/design/analysis-document.md, "What changed"): its stamp says that
//! something changed since, these say what.

use super::ItemId;
use serde::{Deserialize, Serialize};

/// What one of the things a solution was computed from is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MadeKind {
    /// The analysed part, or one body of several with its place.
    Geometry,
    /// The values of the material that count.
    Material,
    /// The settings of the mesh.
    Mesh,
    Restraint,
    Load,
    Connection,
    /// The settings of the study itself.
    Settings,
    /// The result of another study.
    Input,
}

/// One of the things a solution was computed from, as it was then.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MadeOf {
    pub what: MadeKind,
    /// The body, restraint, load, connection or study it is, or whose
    /// material or mesh it is; absent: there is one of its kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemId>,
    /// What it was called.
    pub name: String,
    /// All that counts of it, as a hash.
    pub print: String,
    /// Its main value in words (`100 N`); empty: it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
}

impl MadeOf {
    /// Do both stand for the same thing, changed or not?
    pub fn is_same_thing(&self, other: &MadeOf) -> bool {
        (self.what, self.item) == (other.what, other.item)
    }
}
