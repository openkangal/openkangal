// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Combination study: the solutions of static cases, each so many times, added
//! up.

use super::{Basis, Family, Held, Kind, Shows};
use crate::analysis::gives::OF_STRESS;
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION};
use crate::analysis::{SensorKind::*, Values};

pub(super) const KIND: Kind = Kind {
    base: "Load Combination",
    family: Family::Structure,
    question: "map_ask_combined",
    command: "ana_case_combined",
    prompt: "prompt_ana_case_combined",
    solution: "ana_tree_combined_solution",
    basis: Basis::Solutions,
    held: Held::ByInputs,
    restraints: |_| false,
    loads: None,
    needs_load: None,
    has_values: |_| true,
    needing: |_| None,
    feeds: &[Feed {
        what: SOLUTION,
        name: "ana_feed_solution",
        row: "f_ana_parts",
        needed: Some("ana_missing_cases"),
        // Added up, stresses that stay would count several times.
        from: |s| s.stress_follows_loads() && s.refine.is_none(),
        same_mesh: true,
        adds_up: true,
        choice: FeedChoice::Factor,
    }],
    gives: &OF_STRESS,
    shows: Shows::Stress,
    over_time: false,
    joints_open: false,
    refines: false,
    sensors: &[
        MaxDisplacement,
        MaxVonMises,
        Safety,
        Mass,
        VonMisesAway,
        SafetyAway,
    ],
    first_sensors: 2,
    is_value: |v| matches!(v, Values::Static(_)),
    is_usable: |_| true,
    settings: |_| "combined".into(),
    reads_density: false,
};
