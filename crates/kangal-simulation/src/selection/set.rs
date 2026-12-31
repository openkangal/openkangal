// SPDX-License-Identifier: AGPL-3.0-or-later
//! The named selections of a document, with permanent ids and unique names.
//! Design note: docs/design/analysis-conditions.md.

use super::{EntityKind, EntityRef, Item, ItemError, ItemSet, Rule};
use serde::{Deserialize, Serialize};

/// Permanent number of a named selection. Never used again after a delete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SelectionId(pub u64);

impl From<u64> for SelectionId {
    fn from(n: u64) -> Self {
        SelectionId(n)
    }
}

impl From<SelectionId> for u64 {
    fn from(id: SelectionId) -> u64 {
        id.0
    }
}

/// What happens when picked members are no longer in the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnLoss {
    /// The selection cannot be used until the user confirms the loss or picks
    /// again.
    #[default]
    Ask,
    /// The others go on, with a warning. Nothing left still blocks.
    KeepRest,
}

/// A set of entities of one kind under a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedSelection {
    pub id: SelectionId,
    pub name: String,
    pub kind: EntityKind,
    /// Members picked one by one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picked: Vec<EntityRef>,
    /// Members found by rules, again after every change of the model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// Entities left out although a rule finds them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded: Vec<EntityRef>,
    #[serde(default)]
    pub on_loss: OnLoss,
    /// The number of members the user confirmed; another number is a warning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<usize>,
}

impl NamedSelection {
    /// The loss is accepted: the lost members leave the selection.
    pub fn forget(&mut self, lost: &[EntityRef]) {
        self.picked.retain(|e| !lost.iter().any(|l| l.same(e)));
    }

    /// "3 faces", "all holes of radius 5 mm", "2 faces and all ...".
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if !self.picked.is_empty() || self.rules.is_empty() {
            parts.push(self.kind.count(self.picked.len()));
        }
        parts.extend(self.rules.iter().map(|r| r.describe(self.kind)));
        let mut text = parts.join(" and ");
        if !self.excluded.is_empty() {
            text += &format!(" without {}", self.kind.count(self.excluded.len()));
        }
        text
    }
}

impl Item for NamedSelection {
    type Id = SelectionId;
    const WORD: &'static str = "selection";

    fn id(&self) -> SelectionId {
        self.id
    }

    fn set_id(&mut self, id: SelectionId) {
        self.id = id;
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

/// All named selections of a document.
pub type SelectionSet = ItemSet<NamedSelection>;

impl SelectionSet {
    /// A new empty selection named "Selection.n".
    pub fn add(&mut self, kind: EntityKind) -> SelectionId {
        self.push_new("Selection", |id, name| NamedSelection {
            id,
            name,
            kind,
            picked: Vec::new(),
            rules: Vec::new(),
            excluded: Vec::new(),
            on_loss: OnLoss::default(),
            expected: None,
        })
    }

    /// Takes a selection out. `used_by` are the names of what uses it:
    /// conditions ([`crate::conditions::ConditionSet::users_of`]), local mesh
    /// sizes, connections. Any user refuses the removal.
    pub fn remove_unused(
        &mut self,
        id: SelectionId,
        used_by: &[String],
    ) -> Result<NamedSelection, ItemError> {
        if self.get(id).is_some() && !used_by.is_empty() {
            return Err(ItemError::InUse {
                word: NamedSelection::WORD,
                by: used_by.to_vec(),
            });
        }
        self.take(id)
    }
}
