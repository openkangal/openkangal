// SPDX-License-Identifier: AGPL-3.0-or-later
//! Adjoint: how a result of a computed study changes wherever its surface
//! moves, and with every parameter of the part (docs/design/adjoint.md).

use super::crack_growth::number;
use super::{always, FieldForm, FieldId, Moves, Setting, Settings, StudyForm, TableForm};
use super::{Takes, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLVED};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::Shown;
use crate::units::Quantity as Q;

const ID: &str = "adjoint";

/// The unit is that of the result: it is said with the numbers.
static CHANGE: FieldForm = FieldForm {
    id: "change_per_mm",
    name: "ana_field_change_per_mm",
    quantity: Q::Real,
    is_size: false,
    is_directed: false,
    small_is_bad: false,
};

/// 100: the surface answers alike all over the hump. Near 0 its parts cancel
/// each other, as beside a sharp corner, and the number says little.
static SURE: FieldForm = FieldForm {
    id: "how_alike",
    name: "ana_field_how_alike",
    ..CHANGE
};

static PERCENT: FieldForm = FieldForm {
    id: "percent_per_mm",
    name: "ana_field_percent_per_mm",
    ..CHANGE
};

/// The way the surface should go, as long as the effect is strong there, in
/// percent of the strongest place.
static WAY: FieldForm = FieldForm {
    id: "way_to_go",
    name: "ana_field_way_to_go",
    quantity: Q::Real,
    is_size: true,
    is_directed: true,
    small_is_bad: false,
};

/// The results by their names in files; a new one goes to the end.
const RESULTS: &[&str] = &[
    "stress",
    "displacement",
    "compliance",
    "mass",
    "highest_temperature",
    "temperature",
    "frequency",
    "pressure_loss",
    "wall_force",
    "stress_near",
    "reaction",
    "load_factor",
    "mean_temperature",
    "unevenness",
    "swirl",
    "wall_moment",
    "outflow_temperature",
    "uneven_temperature",
    "hottest_wall",
    "wall_heat",
];

const NAMES: &[&str] = &[
    "ana_adjoint_stress",
    "ana_adjoint_displacement",
    "ana_adjoint_compliance",
    "ana_adjoint_mass",
    "ana_adjoint_highest_temperature",
    "ana_adjoint_temperature",
    "ana_adjoint_frequency",
    "ana_adjoint_pressure_loss",
    "ana_adjoint_wall_force",
    "ana_adjoint_stress_near",
    "ana_adjoint_reaction",
    "ana_adjoint_load_factor",
    "ana_adjoint_mean_temperature",
    "ana_adjoint_unevenness",
    "ana_adjoint_swirl",
    "ana_adjoint_wall_moment",
    "ana_adjoint_outflow_temperature",
    "ana_adjoint_uneven_temperature",
    "ana_adjoint_hottest_wall",
    "ana_adjoint_wall_heat",
];

/// Asked for since files were saved with the others.
pub(super) const LATER: &[&str] = &[
    "beside", "second", "second_x", "second_y", "second_z", "weight",
];

fn has_second(s: &Settings) -> bool {
    s.chosen("beside") != "nothing"
}

fn is_added(s: &Settings) -> bool {
    s.chosen("beside") == "added"
}

/// Is one of the results that are looked at among `ids`?
fn is_any(s: &Settings, ids: &[&str]) -> bool {
    ids.contains(&s.chosen("result")) || has_second(s) && ids.contains(&s.chosen("second"))
}

fn has_place(s: &Settings) -> bool {
    is_any(
        s,
        &["displacement", "temperature", "stress_near", "reaction"],
    )
}

fn is_near(s: &Settings) -> bool {
    is_any(s, &["stress_near"])
}

fn is_frequency(s: &Settings) -> bool {
    is_any(s, &["frequency", "load_factor"])
}

fn is_at_a_place(s: &Settings) -> bool {
    // A moment has a line, and the line goes through a place.
    is_any(s, &["wall_moment"]) || has_place(s) && s.chosen("place") == "given"
}

const fn at(id: &'static str, key: &'static str) -> Setting {
    Setting {
        when: is_at_a_place,
        ..number(id, key, Q::Length, [0.0, -1e6, 1e6])
    }
}

const FORCES: &[&str] = &["wall_force", "reaction", "wall_moment"];

fn is_force(s: &Settings) -> bool {
    FORCES.contains(&s.chosen("result"))
}

fn is_second_force(s: &Settings) -> bool {
    has_second(s) && FORCES.contains(&s.chosen("second"))
}

const fn along(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: is_force,
        ..number(id, key, Q::Real, [usual, -1e3, 1e3])
    }
}

/// The way of a force that is the second result.
const fn along_second(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: is_second_force,
        ..along(id, key, usual)
    }
}

pub static ADJOINT: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Adjoint",
        family: Family::Shape,
        question: "map_ask_adjoint",
        command: "ana_case_adjoint",
        prompt: "prompt_ana_case_adjoint",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        // Whatever its study needs has been looked at there.
        has_values: |_| true,
        feeds: &[Feed {
            what: SOLVED,
            name: "ana_feed_solved",
            row: "f_ana_feed_solved",
            needed: Some("ana_missing_solved"),
            // Which kinds have an adjoint is said when it is computed.
            from: |s| s.kind.about().basis != Basis::Solutions,
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Whole,
        }],
        gives: &GIVES,
        shows: Shows::Form(ID),
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "result",
            key: "f_ana_adjoint_result",
            takes: Takes::Choice {
                ids: RESULTS,
                keys: NAMES,
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "place",
            key: "f_ana_adjoint_place",
            takes: Takes::Choice {
                ids: &["largest", "given"],
                keys: &["ana_adjoint_place_largest", "ana_adjoint_place_given"],
                usual: 0,
            },
            when: has_place,
        },
        at("place_x", "f_ana_adjoint_place_x"),
        at("place_y", "f_ana_adjoint_place_y"),
        at("place_z", "f_ana_adjoint_place_z"),
        Setting {
            when: is_near,
            ..number("near", "f_ana_adjoint_near", Q::Length, [10.0, 1e-3, 1e6])
        },
        Setting {
            id: "mode",
            key: "f_ana_adjoint_mode",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 100,
            },
            when: is_frequency,
        },
        along("way_x", "f_ana_adjoint_way_x", 1.0),
        along("way_y", "f_ana_adjoint_way_y", 0.0),
        along("way_z", "f_ana_adjoint_way_z", 0.0),
        Setting {
            id: "beside",
            key: "f_ana_adjoint_beside",
            takes: Takes::Choice {
                ids: &["nothing", "held", "added"],
                keys: &[
                    "ana_adjoint_beside_nothing",
                    "ana_adjoint_beside_held",
                    "ana_adjoint_beside_added",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "second",
            key: "f_ana_adjoint_second",
            takes: Takes::Choice {
                ids: RESULTS,
                keys: NAMES,
                // The mass: the other side of most trades.
                usual: 3,
            },
            when: has_second,
        },
        along_second("second_x", "f_ana_adjoint_second_x", 0.0),
        along_second("second_y", "f_ana_adjoint_second_y", 1.0),
        along_second("second_z", "f_ana_adjoint_second_z", 0.0),
        Setting {
            when: is_added,
            ..number(
                "weight",
                "f_ana_adjoint_weight",
                Q::Real,
                [1.0, -1e12, 1e12],
            )
        },
        Setting {
            id: "aim",
            key: "f_ana_adjoint_aim",
            takes: Takes::Choice {
                ids: &["smaller", "larger"],
                keys: &["ana_adjoint_smaller", "ana_adjoint_larger"],
                usual: 0,
            },
            when: always,
        },
        // 0: from the pieces of the skin.
        number("radius", "f_ana_adjoint_radius", Q::Length, [0.0, 0.0, 1e6]),
        Setting {
            id: "parameters",
            key: "f_ana_adjoint_parameters",
            takes: Takes::Count {
                usual: 30,
                least: 0,
                most: 500,
            },
            when: always,
        },
        Setting {
            id: "tolerance",
            key: "f_ana_adjoint_tolerance",
            takes: Takes::Choice {
                ids: &["fine", "medium", "coarse"],
                keys: &[
                    "ana_adjoint_fine",
                    "ana_adjoint_medium",
                    "ana_adjoint_coarse",
                ],
                usual: 1,
            },
            when: always,
        },
        Setting {
            id: "checked",
            key: "f_ana_adjoint_checked",
            takes: Takes::Count {
                usual: 0,
                least: 0,
                most: 50,
            },
            when: always,
        },
        Setting {
            id: "others",
            key: "f_ana_adjoint_others",
            takes: Takes::Switch(false),
            when: always,
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[&CHANGE, &PERCENT, &WAY, &SURE],
    tables: &[
        TableForm {
            id: "parameters",
            name: "f_ana_adjoint_table",
            columns: &[
                ("ana_col_parameter", Q::Real),
                ("ana_col_parameter_now", Q::Real),
                ("ana_col_change_of_one", Q::Real),
                ("ana_col_change_unit", Q::Real),
                ("ana_col_change_of_percent", Q::Real),
                ("ana_col_change_of_way", Q::Real),
                ("ana_col_make_it", Q::Real),
                ("ana_col_adjoint_doubt", Q::Real),
                ("ana_col_adjoint_tolerance", Q::Real),
                ("ana_col_adjoint_within", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "checked",
            name: "f_ana_adjoint_checked_table",
            columns: &[
                ("ana_col_parameter", Q::Real),
                ("ana_col_adjoint_step", Q::Real),
                ("ana_col_adjoint_told", Q::Real),
                ("ana_col_adjoint_seen", Q::Real),
                ("ana_col_change_unit", Q::Real),
                ("ana_col_adjoint_holds", Q::Real),
                ("ana_col_adjoint_verdict", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "others",
            name: "f_ana_adjoint_others_table",
            columns: &[
                ("ana_col_adjoint_value", Q::Real),
                ("ana_col_parameter_now", Q::Real),
                ("ana_col_change_of_percent", Q::Real),
                ("ana_col_change_unit", Q::Real),
                ("ana_col_make_it", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("result", "ana_adjoint_now", "Result Now", Q::Real),
        told(
            "strongest",
            "ana_adjoint_strongest",
            "Largest Change Per mm",
            Q::Real,
        ),
        told(
            "radius",
            "ana_adjoint_radius",
            "Radius Of The Hump",
            Q::Length,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&CHANGE)),
        Shown::Form(FieldId(&PERCENT)),
        Shown::Form(FieldId(&WAY)),
        Shown::Form(FieldId(&SURE)),
    ],
    step: None,
};
