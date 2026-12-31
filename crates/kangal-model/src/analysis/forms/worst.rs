// SPDX-License-Identifier: AGPL-3.0-or-later
//! Worst Case study: at every place the largest stress and displacement of
//! several cases, and which case it comes from (docs/design/worst-case.md).

use super::{FieldForm, FieldId, Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "worst_case";

const fn field(id: &'static str, name: &'static str, quantity: Q) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: false,
        small_is_bad: false,
    }
}

pub static WORST_STRESS: FieldForm = field("worst_stress", "ana_field_worst_stress", Q::Pressure);
/// The largest principal stress, 0 where every case presses.
pub static WORST_PULL: FieldForm = field("worst_pull", "ana_field_worst_pull", Q::Pressure);
/// How large the smallest principal stress is where it presses.
pub static WORST_PUSH: FieldForm = field("worst_push", "ana_field_worst_push", Q::Pressure);
pub static WORST_MOVED: FieldForm = field("worst_moved", "ana_field_worst_moved", Q::Length);
/// The number of the case each of them comes from, 0 where nothing is.
pub static RULES_STRESS: FieldForm = field("rules_stress", "ana_field_rules_stress", Q::Real);
pub static RULES_PULL: FieldForm = field("rules_pull", "ana_field_rules_pull", Q::Real);
pub static RULES_PUSH: FieldForm = field("rules_push", "ana_field_rules_push", Q::Real);
pub static RULES_MOVED: FieldForm = field("rules_moved", "ana_field_rules_moved", Q::Real);

pub static WORST: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Worst Case",
        family: Family::Structure,
        question: "map_ask_worst",
        command: "ana_case_worst",
        prompt: "prompt_ana_case_worst",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        has_values: |_| true,
        feeds: &[Feed {
            what: SOLUTION,
            name: "ana_feed_solution",
            row: "f_ana_parts",
            needed: Some("ana_missing_cases"),
            from: |s| s.stress_follows_loads() && s.refine.is_none(),
            same_mesh: true,
            adds_up: true,
            choice: FeedChoice::Factor,
        }],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "stress")),
            SensorKind::Form(Watched::new(ID, "moved")),
            SensorKind::Form(Watched::new(ID, "pull")),
            SensorKind::Form(Watched::new(ID, "push")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[],
    list: None,
    joints: false,
    loads: &[],
    fields: &[
        &WORST_STRESS,
        &RULES_STRESS,
        &WORST_PULL,
        &RULES_PULL,
        &WORST_PUSH,
        &RULES_PUSH,
        &WORST_MOVED,
        &RULES_MOVED,
    ],
    tables: &[TableForm {
        id: "cases",
        name: "f_ana_worst_table",
        columns: &[
            ("ana_col_worst_case", Q::Real),
            ("ana_col_worst_stress", Q::Pressure),
            ("ana_col_worst_pull", Q::Pressure),
            ("ana_col_worst_push", Q::Pressure),
            ("ana_col_worst_moved", Q::Length),
            ("ana_col_worst_share", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("stress", "ana_worst_stress", "Worst Stress", Q::Pressure),
        told("pull", "ana_worst_pull", "Worst Pull", Q::Pressure),
        told("push", "ana_worst_push", "Worst Push", Q::Pressure),
        told("moved", "ana_worst_moved", "Worst Displacement", Q::Length),
    ],
    fields: &[
        Shown::Form(FieldId(&WORST_STRESS)),
        Shown::Form(FieldId(&RULES_STRESS)),
        Shown::Form(FieldId(&WORST_PULL)),
        Shown::Form(FieldId(&RULES_PULL)),
        Shown::Form(FieldId(&WORST_PUSH)),
        Shown::Form(FieldId(&RULES_PUSH)),
        Shown::Form(FieldId(&WORST_MOVED)),
        Shown::Form(FieldId(&RULES_MOVED)),
    ],
    step: None,
};
