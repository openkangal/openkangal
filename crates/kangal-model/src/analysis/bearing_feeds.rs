// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a calculated bearing gives to other studies
//! (docs/design/bearings.md, "Into other studies"): its stiffness and damping
//! over the speed to a shaft bearing, its heat to a heat flow. Unlike other
//! results these go to one restraint or load ([`Input::to`]), so a rotor can
//! stand on several calculated bearings.

use super::forms::{PLAIN_BEARING, ROLLING_BEARING};
use super::graph::{Feed, FeedChoice};
use super::{Analysis, Input, ItemId, Load, Restraint, Study, COURSE};

/// The stiffness and damping of a bearing at every speed.
pub const BEARING: &str = "bearing";
/// The heat it makes at its running speed.
pub const BEARING_HEAT: &str = "bearing_heat";

fn is_bearing(s: &Study) -> bool {
    let own = s.kind.form().map_or("", |f| f.of.id);
    own == ROLLING_BEARING.id || own == PLAIN_BEARING.id
}

pub(super) const BEARING_FEED: Feed = Feed {
    what: BEARING,
    name: "ana_feed_bearing",
    row: "f_ana_feed_bearing",
    needed: None,
    from: is_bearing,
    same_mesh: false,
    adds_up: true,
    choice: FeedChoice::Whole,
};

pub(super) const HEAT_FEED: Feed = Feed {
    what: BEARING_HEAT,
    name: "ana_feed_bearing_heat",
    choice: FeedChoice::Factor,
    ..BEARING_FEED
};

/// What a restraint like `r` can take its values from.
pub fn given_to_restraint(r: &Restraint) -> Option<&'static str> {
    matches!(r, Restraint::ShaftBearing { .. }).then_some(BEARING)
}

/// What a load like `l` can take its value from.
pub fn given_to_load(l: &Load) -> Option<&'static str> {
    matches!(l, Load::HeatFlow(_)).then_some(BEARING_HEAT)
}

impl Feed {
    /// Does it go to one restraint or load, not to the whole study?
    pub fn is_placed(&self) -> bool {
        [BEARING, BEARING_HEAT, COURSE].contains(&self.what)
    }
}

impl Study {
    /// Where the values of its restraint or load `id` come from, when not
    /// from its dialog.
    pub fn given_to(&self, id: ItemId) -> Option<&Input> {
        self.inputs.iter().find(|i| i.to == Some(id))
    }

    /// The restraint or load `id` takes `what` of study `from`, times
    /// `share`; none: its values are its own again.
    pub fn give(&mut self, id: ItemId, given: Option<(ItemId, &str, f64)>) {
        self.inputs.retain(|i| i.to != Some(id));
        self.inputs.extend(given.map(|(from, what, share)| Input {
            factor: share,
            to: Some(id),
            ..Input::new(from, what)
        }));
    }

    /// The restraints or loads that can take `what`.
    fn takers(&self, what: &str) -> Vec<ItemId> {
        let held = self.restraints.iter();
        let held = held.map(|r| (r.id, given_to_restraint(&r.what)));
        let loaded = self.loads.iter().map(|l| (l.id, given_to_load(&l.what)));
        let all = held.chain(loaded).filter(|t| t.1 == Some(what));
        all.map(|t| t.0).collect()
    }

    /// Those of [`Study::takers`] whose values are still their own.
    pub fn open_takers(&self, what: &str) -> Vec<ItemId> {
        let mut all = self.takers(what);
        all.retain(|id| self.given_to(*id).is_none());
        all
    }

    /// Does what goes to one restraint or load go to one that takes it, and
    /// each of them take one thing?
    pub(super) fn is_placed_well(&self, input: &Input) -> bool {
        if input.what == COURSE {
            return self.takes_course(input);
        }
        let placed = self.feed_of(input).is_some_and(Feed::is_placed);
        match input.to {
            None => !placed,
            Some(id) => {
                let same = self.inputs.iter().filter(|i| i.to == Some(id));
                placed && self.takers(&input.what).contains(&id) && same.count() == 1
            }
        }
    }

    /// Lets go of what went to a restraint or load that is gone.
    pub(super) fn drop_lost_given(&mut self) {
        let Study {
            restraints,
            loads,
            inputs,
            ..
        } = self;
        let there =
            |id: ItemId| restraints.iter().any(|r| r.id == id) || loads.iter().any(|l| l.id == id);
        inputs.retain(|i| i.to.is_none_or(there));
    }
}

impl Analysis {
    /// The studies that can give `what`, but for study `to` and those made
    /// with it.
    pub fn givers(&self, what: &str, to: ItemId) -> Vec<&Study> {
        let is_giver = |s: &&Study| match what {
            BEARING | BEARING_HEAT => is_bearing(s) && !self.depends(s, to),
            _ => false,
        };
        self.studies.iter().filter(is_giver).collect()
    }
}

#[cfg(test)]
#[path = "bearing_feeds_tests.rs"]
mod tests;
