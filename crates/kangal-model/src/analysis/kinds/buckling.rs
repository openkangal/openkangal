// SPDX-License-Identifier: AGPL-3.0-or-later
//! Buckling study: how many times the loads of a static case must grow until
//! the part gives way sideways. What holds and loads it is that of the
//! static case it is linked to (docs/design/study-kinds.md, "Buckling").

use super::{is_elastic, Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::gives::OF_BUCKLING;
use crate::analysis::graph::LOADED_NEEDED;
use crate::analysis::{SensorKind::*, Values};

impl StudyKind {
    /// The factors a new buckling case asks for.
    pub const FACTORS: usize = 3;
    /// The most it can ask for: with the loads turned round twice as many.
    pub const MOST_FACTORS: usize = 50;
}

pub(super) const KIND: Kind = Kind {
    base: "Buckling",
    family: Family::Structure,
    question: "map_ask_buckling",
    command: "ana_case_buckling",
    prompt: "prompt_ana_case_buckling",
    solution: "ana_tree_buckling_solution",
    basis: Basis::Mesh,
    held: Held::ByInputs,
    restraints: |_| false,
    loads: None,
    needs_load: None,
    has_values: is_elastic,
    needing: |_| None,
    feeds: &[LOADED_NEEDED],
    gives: &OF_BUCKLING,
    shows: Shows::Shapes,
    over_time: false,
    joints_open: false,
    refines: true,
    sensors: &[LoadFactor, Mass],
    first_sensors: 1,
    is_value: |v| matches!(v, Values::Buckling(_)),
    is_usable: |kind| (1..=StudyKind::MOST_FACTORS).contains(&asked(kind).0),
    settings: |kind| {
        let (factors, turned) = asked(kind);
        format!("buckling {factors} {turned} ")
    },
    reads_density: false,
};

/// How many factors, and whether also for the loads turned round.
fn asked(kind: StudyKind) -> (usize, bool) {
    match kind {
        StudyKind::Buckling { factors, turned } => (factors, turned),
        _ => (0, false),
    }
}
