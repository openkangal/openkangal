// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads of a harmonic case that do not swing together: how many times its
//! size each one is and how far it runs ahead (docs/design/response-cases.md).

use super::{ItemId, Study};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadSwing {
    /// The load.
    pub load: ItemId,
    /// So many times its size.
    pub times: f64,
    /// So far it runs ahead of a load that is not named, degrees.
    pub degrees: f64,
}

impl LoadSwing {
    /// As every load swings that is not named.
    pub fn usual(load: ItemId) -> LoadSwing {
        LoadSwing {
            load,
            times: 1.0,
            degrees: 0.0,
        }
    }

    pub fn is_usual(&self) -> bool {
        self.times == 1.0 && self.degrees == 0.0
    }

    fn is_usable(&self) -> bool {
        self.times.is_finite() && self.degrees.is_finite() && self.degrees.abs() <= 360.0
    }
}

impl Study {
    /// How `load` swings.
    pub fn swing_of(&self, load: ItemId) -> LoadSwing {
        let own = self.swings.iter().find(|w| w.load == load).copied();
        own.unwrap_or(LoadSwing::usual(load))
    }

    /// Does a load swing unlike the others?
    pub fn swings_apart(&self) -> bool {
        self.kind.has_phases() && self.swings.iter().any(|w| !w.is_usual())
    }

    pub(super) fn swings_are_usable(&self) -> bool {
        let once = |(i, w): (usize, &LoadSwing)| self.swings[..i].iter().all(|o| o.load != w.load);
        self.swings.iter().all(LoadSwing::is_usable) && self.swings.iter().enumerate().all(once)
    }

    /// The swings as the stamps write them, by the places of the loads; empty
    /// when all go together.
    pub fn swings_print(&self) -> String {
        if !self.swings_apart() {
            return String::new();
        }
        let of = |l: &super::Item<super::Load>| {
            let own = self.swing_of(l.id);
            format!("swing {} {} ", own.times, own.degrees)
        };
        self.loads.iter().map(of).collect()
    }
}
