// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a nonlinear case as the document keeps them
//! (docs/design/nonlinear-case.md).

use super::{Beside, ItemId, JointCondition, Peak, RoomCourse};
use serde::{Deserialize, Serialize};

/// A state in balance on the way of the loads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StateValue {
    /// How many times the loads act.
    pub factor: f64,
    /// mm.
    pub displacement: Peak,
    /// How far the place that moves most is out, along the way it goes, mm;
    /// below zero on the other side.
    pub path: f64,
    /// MPa, true stress.
    pub von_mises: Peak,
    /// All that was gathered, also to and fro.
    pub plastic_strain: Peak,
    /// Since the start, h, when the largest load stands.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hours: f64,
    /// All that was gathered; absent: nothing creeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creep_strain: Option<Peak>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// What a connection that can part, or a bolt, carries in one state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointState {
    pub connection: ItemId,
    pub state: JointCondition,
    /// The size of the force it carries, N.
    pub force: f64,
    /// Of a bolt, N; below zero it is pressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<f64>,
    /// The area that touches, mm²; 0 for a bolt.
    #[serde(default)]
    pub area: f64,
    /// The largest pressure between the faces, MPa.
    #[serde(default)]
    pub pressure: f64,
    /// The largest distance the faces parted, mm.
    #[serde(default)]
    pub gap: f64,
    /// Up to here, of faces that wear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worn: Option<WornValue>,
    /// Of faces a pressure can enter between.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entered: Option<EnteredValue>,
}

/// What the first and the second side have lost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WornValue {
    /// The deepest place, mm.
    pub depth: [f64; 2],
    /// mm³.
    pub volume: [f64; 2],
}

/// How far a pressure came between two sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EnteredValue {
    /// mm².
    pub area: f64,
    /// With which it pushes them apart, N.
    pub force: f64,
    /// It came out at another edge, or filled the joint.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub through: bool,
}

/// The shape a part has before its loads, when it is drawn under them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FreeShape {
    /// The place that is furthest from where it is drawn, mm; `at` is the drawn
    /// one.
    pub away: Peak,
    /// What each run missed the drawn shape by at most, mm; the last one counts.
    pub misses: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NonlinearValues {
    /// Those kept, in the order they came; the last one is that of the end.
    pub states: Vec<StateValue>,
    /// What the connections that can part and the bolts carry, for each
    /// state; empty: there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<Vec<JointState>>,
    /// Where the way was found step by step: `path` and `factor` of all its
    /// steps, of which only some are kept as states.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
    /// The names of the steps, when the loads went by a table of them. The
    /// factor of a state is then the number of steps done, with the part of
    /// the one it stands in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    /// The pressure in the closed rooms over the factor of the states.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomCourse>,
    /// The largest factor the loads came to in balance.
    pub reached: f64,
    /// Why they came no further; absent: they went their whole way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    /// The part of the volume that has yielded at any time.
    pub yielded: f64,
    /// At the end: what the restraints carry and what the loads bring, N.
    pub reaction: [f64; 3],
    pub applied: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free: Option<FreeShape>,
}

impl NonlinearValues {
    /// The largest values of all states.
    pub fn most(&self, of: fn(&StateValue) -> Peak) -> Peak {
        let all = self.states.iter().map(of);
        let larger = |a: Peak, b: Peak| if b.value > a.value { b } else { a };
        all.fold(Peak::default(), larger)
    }

    /// The largest creep strain of all states.
    pub fn creep_strain(&self) -> Option<f64> {
        let all = self.states.iter().filter_map(|s| s.creep_strain);
        all.map(|p| p.value).reduce(f64::max)
    }

    /// What its pictures have beside the plastic strain.
    pub fn beside(&self) -> Beside {
        let pressed = |j: &JointState| j.pressure > 0.0;
        Beside {
            creep: self.creep_strain().is_some(),
            contact: self.joints.iter().flatten().any(pressed),
            wear: self.joints.iter().flatten().any(|j| j.worn.is_some()),
            free: self.free.is_some(),
        }
    }

    /// The state at the end.
    pub fn last(&self) -> Option<&StateValue> {
        self.states.last()
    }
}
