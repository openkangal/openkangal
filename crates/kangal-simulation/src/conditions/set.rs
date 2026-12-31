// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conditions of one study, with permanent ids and unique names.
//! Design note: docs/design/analysis-conditions.md.

use super::{kind, Condition, ConditionId, Support};
use crate::selection::{Item, ItemError, ItemSet, SelectionId};

impl Item for Condition {
    type Id = ConditionId;
    const WORD: &'static str = "condition";

    fn id(&self) -> ConditionId {
        self.id
    }

    fn set_id(&mut self, id: ConditionId) {
        self.id = id;
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

/// All conditions of a study.
pub type ConditionSet = ItemSet<Condition>;

impl ConditionSet {
    /// A new empty condition of a kind of the table, named after it:
    /// "Pressure.1".
    pub fn add(&mut self, kind_id: &str) -> Result<ConditionId, ItemError> {
        let spec = kind(kind_id).ok_or_else(|| ItemError::UnknownKind(kind_id.to_string()))?;
        Ok(self.push_new(spec.name, |id, name| Condition::new(id, &name, spec.id)))
    }

    /// The copy of a condition, with a name of its own, right behind it.
    pub fn duplicate(&mut self, id: ConditionId) -> Result<ConditionId, ItemError> {
        let place = self.iter().position(|c| c.id == id);
        let (Some(place), Some(original)) = (place, self.get(id).cloned()) else {
            return Err(ItemError::Unknown {
                word: Condition::WORD,
                id: id.0,
            });
        };
        let base = kind(&original.kind).map_or(original.kind.clone(), |k| k.name.to_string());
        let new = self.push_new(&base, |id, name| Condition {
            id,
            name,
            ..original
        });
        self.move_to(new, place + 1)?;
        Ok(new)
    }

    pub fn remove(&mut self, id: ConditionId) -> Result<Condition, ItemError> {
        self.take(id)
    }

    /// The conditions standing on a named selection, switched off or not.
    pub fn users_of(&self, selection: SelectionId) -> Vec<ConditionId> {
        let uses = |c: &&Condition| c.supports.contains(&Support::Selection(selection));
        self.iter().filter(uses).map(|c| c.id).collect()
    }

    /// The names of those conditions, for [`SelectionSet::remove_unused`].
    ///
    /// [`SelectionSet::remove_unused`]: crate::selection::SelectionSet::remove_unused
    pub fn user_names(&self, selection: SelectionId) -> Vec<String> {
        self.users_of(selection)
            .into_iter()
            .filter_map(|id| self.get(id))
            .map(|c| c.name.clone())
            .collect()
    }
}
