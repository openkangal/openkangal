// SPDX-License-Identifier: AGPL-3.0-or-later
//! Restraints and loads that are switched off: kept with their values, but no
//! part of the study. They stand in lists of their own, so whatever reads the
//! restraints and loads of a study, to compute, to compare or to report, sees
//! those that count (docs/design/analysis-options.md, "Switched off").

use super::{Analysis, Input, Item, ItemId, Load, Restraint, Study, Supported};
use serde::{Deserialize, Serialize};

/// What is switched off in a study.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Off {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restraints: Vec<Item<Restraint>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<Item<Load>>,
    /// What other studies gave to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
}

impl Off {
    pub fn is_empty(&self) -> bool {
        self.restraints.is_empty() && self.loads.is_empty()
    }

    pub fn supported(&self) -> impl Iterator<Item = Supported<'_>> {
        let held = self.restraints.iter().map(Item::supported);
        held.chain(self.loads.iter().map(Item::supported))
    }

    pub(super) fn remove(&mut self, ids: &[ItemId]) {
        self.restraints.retain(|r| !ids.contains(&r.id));
        self.loads.retain(|l| !ids.contains(&l.id));
        self.inputs
            .retain(|i| i.to.is_some_and(|t| !ids.contains(&t)));
    }
}

/// Moves item `id` from one list to the end of the other.
fn change<T>(id: ItemId, from: &mut Vec<Item<T>>, to: &mut Vec<Item<T>>) -> bool {
    let Some(at) = from.iter().position(|i| i.id == id) else {
        return false;
    };
    to.push(from.remove(at));
    true
}

impl Study {
    pub fn is_off(&self, id: ItemId) -> bool {
        self.off.supported().any(|i| i.id == id)
    }

    /// Its restraints and loads, those switched off too.
    pub fn with_off(&self) -> impl Iterator<Item = Supported<'_>> {
        self.supported().chain(self.off.supported())
    }

    fn turn_off(&mut self, id: ItemId) -> bool {
        let moved = change(id, &mut self.restraints, &mut self.off.restraints)
            || change(id, &mut self.loads, &mut self.off.loads);
        if moved {
            let (given, rest) = std::mem::take(&mut self.inputs)
                .into_iter()
                .partition(|i| i.to == Some(id));
            self.inputs = rest;
            let given: Vec<Input> = given;
            self.off.inputs.extend(given);
        }
        moved
    }

    /// Switches `id` on; what was given to it is handed back.
    fn turn_on(&mut self, id: ItemId) -> Option<Vec<Input>> {
        let moved = change(id, &mut self.off.restraints, &mut self.restraints)
            || change(id, &mut self.off.loads, &mut self.loads);
        let (given, rest) = std::mem::take(&mut self.off.inputs)
            .into_iter()
            .partition(|i| i.to == Some(id));
        self.off.inputs = rest;
        moved.then_some(given)
    }
}

impl Analysis {
    /// Is restraint or load `id` switched off? `None` when it is none.
    pub fn is_switched_off(&self, id: ItemId) -> Option<bool> {
        let of = |s: &Study| s.with_off().any(|i| i.id == id);
        let study = self.studies.iter().find(|s| of(s))?;
        Some(study.is_off(id))
    }

    /// Switches each of the restraints and loads `ids` on or off; false when
    /// nothing changed. What another study gave to one comes back with it, if
    /// it still can.
    pub fn switch(&mut self, ids: &[ItemId], on: bool) -> bool {
        let mut changed = false;
        for &id in ids {
            let Some(at) = self
                .studies
                .iter()
                .position(|s| s.is_off(id) == on && s.holds(id))
            else {
                continue;
            };
            if !on {
                changed |= self.studies[at].turn_off(id);
                continue;
            }
            let Some(given) = self.studies[at].turn_on(id) else {
                continue;
            };
            changed = true;
            let own = self.studies[at].id;
            for input in given {
                // Gone, or taken from this study itself since.
                let gives = self
                    .study(input.from)
                    .is_some_and(|s| !self.depends(s, own));
                if !gives {
                    continue;
                }
                let study = &mut self.studies[at];
                study.inputs.push(input.clone());
                if !study.is_placed_well(&input) {
                    study.inputs.pop();
                }
            }
        }
        changed
    }
}

#[cfg(test)]
#[path = "off_tests.rs"]
mod tests;
