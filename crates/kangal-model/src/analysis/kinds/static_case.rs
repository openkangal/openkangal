// SPDX-License-Identifier: AGPL-3.0-or-later
//! Static study: displacements and stresses under loads that stand still.

use super::heat::gives_temperature;
use super::{is_elastic, Basis, Family, Held, Kind, Shows};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::OF_STRESS;
use crate::analysis::graph::{
    Feed, FeedChoice, CUT_FEED, FLOW_PUSH_FEED, HARDEST_PUSH_FEED, MEAN_PUSH_FEED, RESIDUAL_FEED,
    TEMPERATURE,
};
use crate::analysis::{SensorKind::*, Values};

pub(super) const KIND: Kind = Kind {
    base: "Static",
    family: Family::Structure,
    question: "map_ask_static",
    command: "ana_case_static",
    prompt: "prompt_ana_case_static",
    solution: "ana_tree_solution",
    basis: Basis::Mesh,
    held: Held::Must,
    restraints: |r| !r.is_of_rotor(),
    loads: Some(|l| l.is_of_structure()),
    needs_load: None,
    has_values: is_elastic,
    needing: |_| None,
    feeds: &[
        Feed {
            what: TEMPERATURE,
            name: "ana_feed_temperature",
            row: "f_ana_feed_temperature",
            needed: None,
            from: |s| gives_temperature(s.kind),
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Moment,
        },
        RESIDUAL_FEED,
        MEAN_PUSH_FEED,
        HARDEST_PUSH_FEED,
        FLOW_PUSH_FEED,
        COURSE_FEED,
        CUT_FEED,
    ],
    gives: &OF_STRESS,
    shows: Shows::Stress,
    over_time: false,
    joints_open: true,
    refines: true,
    sensors: &[
        MaxDisplacement,
        MaxVonMises,
        Energy,
        Mass,
        Safety,
        Error,
        VonMisesAway,
        SafetyAway,
    ],
    first_sensors: 3,
    is_value: |v| matches!(v, Values::Static(_)),
    is_usable: |_| true,
    settings: |_| String::new(),
    reads_density: false,
};
