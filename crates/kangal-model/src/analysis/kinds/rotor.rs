// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor Dynamics study: how a turning shaft with wheels whirls on its bearings, and
//! the speeds at which it is dangerous (docs/design/study-kinds.md,
//! "Rotors").

use super::{is_elastic, Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::bearing_feeds::BEARING_FEED;
use crate::analysis::forms::HOUSING_FEED;
use crate::analysis::gives::OF_ROTOR;
use crate::analysis::{Restraint, SensorKind::*, Values};
use serde::{Deserialize, Serialize};

/// Which speeds a rotor is looked at for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Speeds {
    /// From rest up to this, turns per minute.
    pub most: f64,
    /// The speed it is made for, turns per minute: the critical ones should
    /// be far from it. 0: not said.
    #[serde(default)]
    pub running: f64,
    /// So many motions are followed, the lowest ones.
    pub motions: u32,
    /// Besides once a turn it is driven so many times a turn, by blades or a
    /// coupling out of line. 0: nothing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub also: f64,
    /// It twists about its axis instead of bending across it.
    #[serde(default, skip_serializing_if = "is_off")]
    pub twisting: bool,
    /// Above it: it runs at every speed from `running` up to this one, turns
    /// per minute. 0: at one speed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub running_to: f64,
    /// How far the critical speeds should be from where it runs, as a part of
    /// the running speed. 0: not said.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub apart: f64,
    /// A critical speed whose peak is no more than so many times as high as at rest
    /// may be anywhere. 0: none may.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub harmless: f64,
    /// The critical speeds are worked out for bearings of every stiffness in
    /// this range as well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<StiffnessRange>,
}

/// The stiffnesses the bearings of a rotor are tried with, N/mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StiffnessRange {
    pub least: f64,
    pub most: f64,
}

impl StiffnessRange {
    pub const USUAL: StiffnessRange = StiffnessRange {
        least: 1e3,
        most: 1e7,
    };

    fn is_usable(&self) -> bool {
        self.least > 0.0 && self.most > self.least && self.most.is_finite()
    }
}

fn is_off(on: &bool) -> bool {
    !on
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Speeds {
    pub const USUAL: Speeds = Speeds {
        most: 30_000.0,
        running: 0.0,
        motions: 6,
        also: 0.0,
        twisting: false,
        running_to: 0.0,
        apart: 0.0,
        harmless: 0.0,
        map: None,
    };
    pub const MOST_MOTIONS: u32 = 20;

    /// From where to where it runs, turns per minute; 0: not said.
    pub fn runs(&self) -> [f64; 2] {
        [self.running, self.running.max(self.running_to)]
    }

    /// The running speed is only compared with while it bends; the torques of
    /// a line that twists are worked out there.
    fn stamp(&self) -> String {
        let Speeds {
            most,
            running,
            motions,
            also,
            twisting,
            running_to,
            map,
            // These judge what came out.
            apart: _,
            harmless: _,
        } = self;
        let mut text = format!("rotor {most} {motions} {also} ");
        if *twisting {
            text += &format!("twisting {running} {running_to} ");
        }
        if let (Some(range), false) = (map, *twisting) {
            text += &format!("map {} {} ", range.least, range.most);
        }
        text
    }

    fn is_usable(&self) -> bool {
        let sound = |v: f64| v.is_finite() && v >= 0.0;
        sound(self.most)
            && self.most > 0.0
            && sound(self.running)
            && [self.also, self.running_to, self.apart, self.harmless]
                .into_iter()
                .all(sound)
            && self.map.is_none_or(|m| m.is_usable())
            && (1..=Speeds::MOST_MOTIONS).contains(&self.motions)
    }
}

pub(super) const KIND: Kind = Kind {
    base: "Rotor Dynamics",
    family: Family::Vibration,
    question: "map_ask_rotor",
    command: "ana_case_rotor",
    prompt: "prompt_ana_case_rotor",
    solution: "ana_tree_rotor_solution",
    basis: Basis::Mesh,
    held: Held::Must,
    restraints: Restraint::is_of_rotor,
    loads: None,
    needs_load: None,
    has_values: is_elastic,
    needing: |_| None,
    feeds: &[BEARING_FEED, HOUSING_FEED],
    gives: &OF_ROTOR,
    shows: Shows::Shapes,
    over_time: false,
    joints_open: false,
    refines: false,
    sensors: &[CriticalSpeed, Mass],
    first_sensors: 1,
    is_value: |v| matches!(v, Values::Rotor(_)),
    is_usable: |kind| matches!(kind, StudyKind::Rotor(s) if s.is_usable()),
    settings: |kind| match kind {
        StudyKind::Rotor(s) => s.stamp(),
        _ => String::new(),
    },
    reads_density: true,
};
