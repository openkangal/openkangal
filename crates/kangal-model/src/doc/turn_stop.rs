// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a side of a shaft or groove turns up to instead of by an angle
//! (docs/design/revolve.md §8).

use super::{FeatureId, Revolution};
use crate::sketch::Support;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum TurnStop {
    /// The next face of the body each point of the profile meets.
    UpToNext,
    /// A plane, or a face carried on beyond its edges.
    UpToFace(Support),
}

impl TurnStop {
    pub fn target(&self) -> Option<&Support> {
        match self {
            TurnStop::UpToNext => None,
            TurnStop::UpToFace(target) => Some(target),
        }
    }

    pub fn target_mut(&mut self) -> Option<&mut Support> {
        match self {
            TurnStop::UpToNext => None,
            TurnStop::UpToFace(target) => Some(target),
        }
    }
}

impl Revolution {
    /// Does a side turn up to something?
    pub fn is_stopped(&self) -> bool {
        self.first_stop.is_some() || self.second_stop.is_some()
    }

    /// The features the sides turn up to.
    pub fn stop_features(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let stops = self.first_stop.iter().chain(&self.second_stop);
        stops.filter_map(|s| s.target().map(|t| t.feature()))
    }
}
