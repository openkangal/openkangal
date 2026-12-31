// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Fatigue study: how many loads the toes of welds stand, by the
//! structural stress beside them, and their roots, by the force in the
//! throat, each with the class of the weld
//! (docs/design/weld-fatigue.md).

use super::weld_root::WELD_ROOT;
use super::{always, ChartForm, FacesNeeded, FieldForm, FieldId, LoadForm, Moves, Setting};
use super::{Settings, StudyForm, Symbol, TableForm, Takes, Watched, PLAIN};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows, SECOND};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "weld_fatigue";
const TOE_ID: &str = "weld_toe";

const fn field(id: &'static str, name: &'static str, quantity: Q, small_is_bad: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: false,
        small_is_bad,
    }
}

/// The share of the life after the wanted repeats, and the repeats until it
/// cracks, beside the toes.
pub static WELD_USED: FieldForm = field("weld_used", "ana_field_weld_used", Q::Real, false);
pub static WELD_LIFE: FieldForm = field("weld_life", "ana_field_weld_life", Q::Real, true);
/// The range of the structural stress across the weld.
pub static WELD_RANGE: FieldForm = field("weld_range", "ana_field_weld_range", Q::Pressure, false);

pub(super) const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

pub(super) const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when: always,
    }
}

fn is_on_a_plate(s: &Settings) -> bool {
    s.chosen("read") != "edge"
}

/// The first face is the plate the stress is read on, the others are the
/// weld or what is welded to it.
pub static WELD_TOE: LoadForm = LoadForm {
    id: TOE_ID,
    base: "Weld Toe",
    command: "ana_weld_toe",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "class",
            "f_ana_toe_class",
            &["fillet", "full", "own"],
            &["ana_toe_fillet", "ana_toe_full", "ana_toe_own"],
        ),
        Setting {
            when: |s| s.chosen("class") == "own",
            ..number(
                "own_class",
                "f_ana_toe_own_class",
                Q::Pressure,
                [90.0, 1.0, 1000.0],
            )
        },
        number(
            "shear_class",
            "f_ana_toe_shear_class",
            Q::Pressure,
            [80.0, 0.0, 1000.0],
        ),
        choice(
            "read",
            "f_ana_toe_read",
            &["linear", "quadratic", "coarse", "edge"],
            &[
                "ana_toe_linear",
                "ana_toe_quadratic",
                "ana_toe_coarse",
                "ana_toe_edge",
            ],
        ),
        Setting {
            when: is_on_a_plate,
            ..number(
                "thickness",
                "f_ana_toe_thickness",
                Q::Length,
                [10.0, 0.1, 1e4],
            )
        },
        Setting {
            when: |s| is_on_a_plate(s) && s.get("thickness") > 25.0,
            ..number("weaker", "f_ana_toe_weaker", Q::Real, [0.3, 0.0, 1.0])
        },
        number("raised", "f_ana_toe_raised", Q::Real, [1.0, 1.0, 10.0]),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_weld_case",
};

pub static WELD_FATIGUE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Weld Fatigue",
        family: Family::Life,
        question: "map_ask_weld_fatigue",
        command: "ana_case_weld_fatigue",
        prompt: "prompt_ana_case_weld_fatigue",
        basis: Basis::Solutions,
        held: Held::ByInputs,
        needs_load: Some((
            |l| l.is_form(TOE_ID) || l.is_form(WELD_ROOT.id),
            "ana_missing_weld_toe",
        )),
        // The class says it all.
        has_values: |_| true,
        feeds: &[
            Feed {
                what: SOLUTION,
                name: "ana_feed_solution",
                row: "f_ana_feed_stresses",
                needed: Some("ana_missing_stresses"),
                from: |s| s.stress_follows_loads(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Factor,
            },
            Feed {
                what: SECOND,
                name: "ana_feed_second",
                row: "f_ana_feed_weld_second",
                needed: None,
                from: |s| s.stress_follows_loads(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
            COURSE_FEED,
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "used")),
            SensorKind::Form(Watched::new(ID, "life")),
            SensorKind::Form(Watched::new(ID, "reserve")),
            SensorKind::Form(Watched::new(ID, "range")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "comes",
            "f_ana_toe_comes",
            &["zero", "reversed", "table"],
            &["ana_comes_zero", "ana_comes_reversed", "ana_toe_table"],
        ),
        number("wanted", "f_ana_wanted_life", Q::Real, [2e6, 1.0, 1e12]),
        choice(
            "rules",
            "f_ana_toe_rules",
            &["eurocode", "institute"],
            &["ana_toe_eurocode", "ana_toe_institute"],
        ),
        number("safety", "f_ana_toe_safety", Q::Real, [1.35, 1.0, 10.0]),
    ],
    list: None,
    joints: false,
    loads: &[&WELD_TOE, &WELD_ROOT],
    fields: &[&WELD_USED, &WELD_LIFE, &WELD_RANGE],
    tables: &[TableForm {
        id: "welds",
        name: "f_ana_toe_table",
        columns: &[
            ("ana_col_toe", Q::Real),
            ("ana_col_toe_length", Q::Length),
            ("ana_col_toe_range", Q::Pressure),
            ("ana_col_toe_life", Q::Real),
            ("ana_col_toe_used", Q::Real),
            ("ana_col_toe_shear", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[ChartForm {
        id: "along",
        name: "f_ana_toe_chart",
        x: ("ana_axis_weld_along", Q::Length),
        y: ("ana_axis_weld_range", Q::Pressure),
        logarithmic: [false; 2],
    }],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("used", "ana_toe_used", "Weld Life Used", Q::Real),
        told("life", "ana_toe_life", "Weld Life", Q::Real),
        told("reserve", "ana_toe_reserve", "Weld Reserve", Q::Real),
        told(
            "range",
            "ana_toe_range",
            "Structural Stress Range",
            Q::Pressure,
        ),
        told(
            "by_shear",
            "ana_toe_by_shear",
            "Weld Life Used By Shear",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&WELD_USED)),
        Shown::Form(FieldId(&WELD_LIFE)),
        Shown::Form(FieldId(&WELD_RANGE)),
    ],
    step: None,
};
