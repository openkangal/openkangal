// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of steps of a nonlinear case (docs/design/nonlinear-case.md,
//! "Steps"): a row for each step, and in it what changes: each load, each bolt
//! and the supports that move go straight to a value of their own. What a step
//! does not name stays as the step before left it.

use super::{Analysis, Behaviour, Item, ItemId, Motion, Restraint, Study, StudyKind, Way};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The most steps of a table, and states kept in one of them.
pub const MOST_STEPS: usize = 200;
pub const MOST_KEPT: u32 = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadStep {
    pub name: String,
    /// So long it takes, h, while metals creep; 0: at once.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hours: f64,
    /// So many states of it are kept, evenly spread, its end among them.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub kept: u32,
    /// How many times the displacements the restraints ask for; absent: as
    /// before, at first none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<f64>,
    /// What changes, each item once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<StepCell>,
    /// What comes or goes at its start, each item once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<StepChange>,
}

/// A body, a connection between faces or a restraint that is there from the
/// step on, or no longer. What comes in its first change was not there before.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepChange {
    pub item: ItemId,
    pub there: bool,
    /// Of a body that comes: it is without stress at this temperature, °C;
    /// absent: at the one its places have then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_at: Option<f64>,
}

/// What a step does with one load or bolt.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepCell {
    /// A load of the study or a bolt among the connections;
    /// [`StepCell::GIVEN`]: what other studies and analyses load it with.
    pub item: ItemId,
    /// A load goes to so many times its size, a bolt to so many times the
    /// tension it is tightened to; at 0 it is loose. A bolt a later step does
    /// not name keeps the length it came to.
    pub times: f64,
}

impl StepCell {
    /// Temperatures and pressures that come in from elsewhere: no item has
    /// this id.
    pub const GIVEN: ItemId = 0;
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn one() -> u32 {
    1
}

fn is_one(v: &u32) -> bool {
    *v == 1
}

impl LoadStep {
    /// A step in which nothing changes yet.
    pub fn new(name: String) -> LoadStep {
        LoadStep {
            name,
            hours: 0.0,
            kept: 1,
            moved: None,
            cells: Vec::new(),
            changes: Vec::new(),
        }
    }

    pub fn times(&self, item: ItemId) -> Option<f64> {
        self.cells.iter().find(|c| c.item == item).map(|c| c.times)
    }

    /// `None`: the step leaves the item as it is.
    pub fn set(&mut self, item: ItemId, times: Option<f64>) {
        self.cells.retain(|c| c.item != item);
        self.cells
            .extend(times.map(|times| StepCell { item, times }));
        self.cells.sort_by_key(|c| c.item);
    }

    pub fn change(&self, item: ItemId) -> Option<StepChange> {
        self.changes.iter().find(|c| c.item == item).copied()
    }

    /// `None`: the step leaves it as it is.
    pub fn set_change(&mut self, item: ItemId, change: Option<StepChange>) {
        self.changes.retain(|c| c.item != item);
        self.changes.extend(change);
        self.changes.sort_by_key(|c| c.item);
    }

    fn is_usable(&self) -> bool {
        let changed: BTreeSet<ItemId> = self.changes.iter().map(|c| c.item).collect();
        let warm = |c: &StepChange| {
            let own = |t: f64| t.is_finite() && t > -273.15;
            c.free_at.is_none_or(|t| c.there && own(t))
        };
        let items: BTreeSet<ItemId> = self.cells.iter().map(|c| c.item).collect();
        self.hours.is_finite()
            && self.hours >= 0.0
            && (1..=MOST_KEPT).contains(&self.kept)
            && self.moved.is_none_or(f64::is_finite)
            && self.cells.iter().all(|c| c.times.is_finite())
            && items.len() == self.cells.len()
            && changed.len() == self.changes.len()
            && self.changes.iter().all(warm)
    }
}

impl Study {
    /// Do its loads go as its table of steps says?
    pub fn goes_by_steps(&self) -> bool {
        matches!(self.kind, StudyKind::Nonlinear(l) if l.way == Way::Steps)
    }

    /// The steps that count.
    pub fn steps_taken(&self) -> &[LoadStep] {
        match self.goes_by_steps() {
            true => &self.steps,
            false => &[],
        }
    }

    /// The same study with its first `count` steps alone.
    pub fn up_to_step(&self, count: usize) -> Study {
        let mut out = self.clone();
        out.steps.truncate(count);
        out
    }

    pub(super) fn steps_are_usable(&self) -> bool {
        let takes = matches!(self.kind, StudyKind::Nonlinear(_));
        (takes || self.steps.is_empty())
            && self.steps.len() <= MOST_STEPS
            && self.steps.iter().all(LoadStep::is_usable)
    }

    /// Takes out what the steps say of items that are gone.
    pub(super) fn forget_in_steps(&mut self, gone: &[ItemId]) {
        for step in &mut self.steps {
            step.cells.retain(|c| !gone.contains(&c.item));
            step.changes.retain(|c| !gone.contains(&c.item));
        }
    }

    /// The steps as the stamps write them: ids are not in a stamp, so each item
    /// stands with its place. Empty when they do not count.
    pub fn steps_print(&self, a: &Analysis) -> String {
        let mut text = String::new();
        for s in self.steps_taken() {
            text += &format!("step {} {} {:?}", s.hours, s.kept, s.moved);
            for c in &s.cells {
                let load = self.loads.iter().position(|l| l.id == c.item);
                let bolt = a.connections.iter().position(|b| b.id == c.item);
                text += &format!(" {load:?} {bolt:?} {}", c.times);
            }
            for c in &s.changes {
                let body = a.bodies.iter().position(|b| b.id == c.item);
                let pair = a.connections.iter().position(|b| b.id == c.item);
                let held = self.restraints.iter().position(|r| r.id == c.item);
                let (there, at) = (c.there, c.free_at);
                text += &format!(" {body:?} {pair:?} {held:?} {there} {at:?}");
            }
        }
        text
    }
}

impl Analysis {
    /// The connections that steps can switch: pairs of faces.
    pub fn pairs_of_faces(&self) -> impl Iterator<Item = (ItemId, &str)> {
        let pair = |b: &Behaviour| {
            matches!(
                b,
                Behaviour::Bonded
                    | Behaviour::Sliding
                    | Behaviour::Touching
                    | Behaviour::Friction(_)
                    | Behaviour::Rough
                    | Behaviour::Glued(_)
            )
        };
        let own = self.connections.iter().filter(move |c| pair(&c.behaviour));
        own.map(|c| (c.id, c.name.as_str()))
    }

    /// The bolts that steps can lead: those that are beams, with the tension
    /// they are tightened to.
    pub fn bolts_tightened(&self) -> impl Iterator<Item = (ItemId, &str)> {
        self.connections.iter().filter_map(|c| match &c.behaviour {
            Behaviour::Bolt(b) if b.preload.is_some() => Some((c.id, c.name.as_str())),
            _ => None,
        })
    }
}

/// Do restraints of `study` ask for a displacement that steps can lead?
pub fn asks_for_motion(study: &Study) -> bool {
    let moves = |r: &Item<Restraint>| match r.what {
        Restraint::Directions { values, .. } => values.iter().flatten().any(|v| *v != 0.0),
        Restraint::Point(hold) => {
            let drives = |m: &Motion| matches!(m, Motion::Driven(by) if *by != 0.0);
            hold.motions.iter().any(drives)
        }
        _ => false,
    };
    study.restraints.iter().any(moves)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_there_once_and_can_go() {
        let mut step = LoadStep::new("Press".into());
        step.set(4, Some(1.0));
        step.set(2, Some(0.5));
        step.set(4, Some(2.0));
        assert_eq!((step.times(4), step.cells.len()), (Some(2.0), 2));
        assert!(step.is_usable());
        step.set(4, None);
        assert_eq!(step.times(4), None);
        step.cells.push(StepCell {
            item: 2,
            times: 0.0,
        });
        assert!(!step.is_usable(), "one item twice");
    }

    #[test]
    fn only_what_comes_has_a_temperature() {
        let mut step = LoadStep::new("Bead".into());
        let change = |there, free_at| StepChange {
            item: 3,
            there,
            free_at,
        };
        step.set_change(3, Some(change(true, Some(1400.0))));
        assert!(step.is_usable());
        step.set_change(3, Some(change(false, Some(1400.0))));
        assert_eq!(step.changes.len(), 1);
        assert!(!step.is_usable());
        step.set_change(3, None);
        assert!(step.is_usable() && step.change(3).is_none());
    }

    #[test]
    fn a_step_writes_only_what_it_says() {
        let step = LoadStep::new("Rest".into());
        let text = serde_json::to_string(&step).unwrap();
        assert_eq!(text, r#"{"name":"Rest"}"#);
        assert_eq!(serde_json::from_str::<LoadStep>(&text).unwrap(), step);
    }
}
