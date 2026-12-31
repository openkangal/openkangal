// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Field study: a whole field of temperatures, stresses or pressures for
//! new inputs, learned from finished runs on one mesh (docs/design/
//! fast-models.md, "Fields").

use super::shape::number;
use super::{Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "fast_field";

/// The runs it learns from, by the names of their inputs; run `n` has the
/// settings `first_n` and `second_n`.
pub const RUNS: [&str; 8] = [
    "run_1", "run_2", "run_3", "run_4", "run_5", "run_6", "run_7", "run_8",
];

const fn run(
    what: &'static str,
    name: &'static str,
    row: &'static str,
    needed: Option<&'static str>,
) -> Feed {
    Feed {
        what,
        name,
        row,
        needed,
        from: |s| {
            let shows = s.kind.about().shows;
            let known = matches!(shows, Shows::Heat | Shows::HeatOfCurrent | Shows::Flow);
            (known || s.gives_stress()) && s.refine.is_none()
        },
        same_mesh: true,
        adds_up: false,
        choice: FeedChoice::Whole,
    }
}

const fn input(id: &'static str, key: &'static str, when: fn(&Settings) -> bool) -> Setting {
    Setting {
        when,
        ..number(id, key, Q::Real, [0.0, -1e12, 1e12])
    }
}

fn both(s: &Settings) -> bool {
    s.chosen("inputs") == "two"
}

pub static FAST_FIELD: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Fast Field",
        family: Family::Structure,
        question: "map_ask_fast_field",
        command: "ana_case_fast_field",
        prompt: "prompt_ana_case_fast_field",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        has_values: |_| true,
        feeds: &[
            run(
                RUNS[0],
                "ana_feed_fast_run_1",
                "f_ana_feed_fast_run_1",
                Some("ana_missing_fast_runs"),
            ),
            run(
                RUNS[1],
                "ana_feed_fast_run_2",
                "f_ana_feed_fast_run_2",
                None,
            ),
            run(
                RUNS[2],
                "ana_feed_fast_run_3",
                "f_ana_feed_fast_run_3",
                None,
            ),
            run(
                RUNS[3],
                "ana_feed_fast_run_4",
                "f_ana_feed_fast_run_4",
                None,
            ),
            run(
                RUNS[4],
                "ana_feed_fast_run_5",
                "f_ana_feed_fast_run_5",
                None,
            ),
            run(
                RUNS[5],
                "ana_feed_fast_run_6",
                "f_ana_feed_fast_run_6",
                None,
            ),
            run(
                RUNS[6],
                "ana_feed_fast_run_7",
                "f_ana_feed_fast_run_7",
                None,
            ),
            run(
                RUNS[7],
                "ana_feed_fast_run_8",
                "f_ana_feed_fast_run_8",
                None,
            ),
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "error")),
            SensorKind::Form(Watched::new(ID, "stress")),
            SensorKind::Form(Watched::new(ID, "highest")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "inputs",
            key: "f_ana_fast_inputs",
            takes: Takes::Choice {
                ids: &["one", "two"],
                keys: &["ana_fast_one_input", "ana_fast_two_inputs"],
                usual: 0,
            },
            when: super::always,
        },
        input("first", "f_ana_fast_first", super::always),
        input("second", "f_ana_fast_second", both),
        input("first_1", "f_ana_fast_first_1", super::always),
        input("second_1", "f_ana_fast_second_1", both),
        input("first_2", "f_ana_fast_first_2", super::always),
        input("second_2", "f_ana_fast_second_2", both),
        input("first_3", "f_ana_fast_first_3", super::always),
        input("second_3", "f_ana_fast_second_3", both),
        input("first_4", "f_ana_fast_first_4", super::always),
        input("second_4", "f_ana_fast_second_4", both),
        input("first_5", "f_ana_fast_first_5", super::always),
        input("second_5", "f_ana_fast_second_5", both),
        input("first_6", "f_ana_fast_first_6", super::always),
        input("second_6", "f_ana_fast_second_6", both),
        input("first_7", "f_ana_fast_first_7", super::always),
        input("second_7", "f_ana_fast_second_7", both),
        input("first_8", "f_ana_fast_first_8", super::always),
        input("second_8", "f_ana_fast_second_8", both),
        Setting {
            id: "course",
            key: "f_ana_fast_bends",
            takes: Takes::Choice {
                ids: &["best", "straight"],
                keys: &["ana_fast_best", "ana_fast_straight"],
                usual: 0,
            },
            when: super::always,
        },
        // The last so many runs only test it.
        Setting {
            id: "testing",
            key: "f_ana_fast_testing",
            takes: Takes::Count {
                usual: 0,
                least: 0,
                most: 4,
            },
            when: super::always,
        },
        number(
            "wished",
            "f_ana_fast_field_wished",
            Q::Real,
            [2.0, 0.01, 50.0],
        ),
        Setting {
            takes: Takes::Switch(false),
            ..number("outside", "f_ana_fast_outside", Q::Real, [0.0; 3])
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "runs",
            name: "f_ana_fast_runs",
            columns: &[
                ("ana_col_fast_run", Q::Real),
                ("ana_col_fast_first", Q::Real),
                ("ana_col_fast_second", Q::Real),
                ("ana_col_fast_miss", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "values",
            name: "f_ana_fast_values",
            columns: &[
                ("ana_col_fast_value", Q::Real),
                ("ana_col_fast_shapes", Q::Real),
                ("ana_col_fast_course", Q::Real),
                ("ana_col_fast_error", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        // Percent.
        told("error", "ana_fast_field_error", "Told Error", Q::Real),
        told("stress", "ana_fast_stress", "Foretold Stress", Q::Pressure),
        told(
            "moved",
            "ana_fast_moved",
            "Foretold Displacement",
            Q::Length,
        ),
        told(
            "highest",
            "ana_fast_warmest",
            "Foretold Temperature",
            Q::Temperature,
        ),
    ],
    fields: &[
        Shown::VonMises,
        Shown::PrincipalMax,
        Shown::PrincipalMin,
        Shown::Displacement,
        Shown::Temperature,
        Shown::FlowPressure,
        Shown::Film,
    ],
    step: None,
};
