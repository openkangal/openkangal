// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural Frequencies study: the lowest natural frequencies.

use super::{is_elastic, Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::gives::OF_MODES;
use crate::analysis::graph::LOADED_FEED;
use crate::analysis::{Restraint, SensorKind::*, Values};

impl StudyKind {
    /// The modes a new study with modes asks for.
    pub const MODES: usize = 10;
    /// The most it can ask for.
    pub const MOST_MODES: usize = 100;
}

pub(super) const KIND: Kind = Kind {
    base: "Natural Frequencies",
    family: Family::Vibration,
    question: "map_ask_frequency",
    command: "ana_case_frequency",
    prompt: "prompt_ana_case_frequency",
    solution: "ana_tree_frequency_solution",
    basis: Basis::Mesh,
    held: Held::CanFloat,
    restraints: Restraint::holds_or_leads,
    loads: None,
    needs_load: None,
    has_values: is_elastic,
    needing: |_| None,
    feeds: &[LOADED_FEED],
    gives: &OF_MODES,
    shows: Shows::Shapes,
    over_time: false,
    joints_open: false,
    refines: true,
    sensors: &[Frequencies, Mass],
    first_sensors: 2,
    is_value: |v| matches!(v, Values::Frequency(_)),
    is_usable: |kind| (1..=StudyKind::MOST_MODES).contains(&modes(kind)),
    settings: |kind| format!("frequency {} ", modes(kind)),
    reads_density: true,
};

fn modes(kind: StudyKind) -> usize {
    match kind {
        StudyKind::Frequency { modes } => modes,
        _ => 0,
    }
}
