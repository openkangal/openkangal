// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dies and Screws study: what melts and other thick liquids do in long
//! channels, in outlets of one room, in the metering zone of a screw and in a
//! drawn thread, by formula. Numbers alone: no body.

use super::{
    always, ChartForm, Line, LoadForm, Moves, RowsForm, Setting, Settings, StudyForm, Symbol,
    TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind};
use crate::units::Quantity as Q;

const ID: &str = "dies";
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// Channels that lead from one room to the outside.
pub static DIE_OUTLETS: LoadForm = LoadForm {
    id: "die_outlets",
    base: "Outlets of a Die",
    command: "ana_die_outlets",
    faces: FacesNeeded::None,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_dies",
};

/// Shear stress over the rate, as a rheometer tells them.
pub static MEASURED_FLOW: LoadForm = LoadForm {
    id: "measured_flow",
    base: "Measured Flow Curve",
    command: "ana_measured_flow",
    faces: FacesNeeded::None,
    settings: &[Setting {
        id: "by",
        key: "f_ana_measured_flow_by",
        takes: Takes::Choice {
            ids: &["true", "bore"],
            keys: &["ana_measured_true", "ana_measured_bore"],
            usual: 0,
        },
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_dies",
};

/// The lengths of the outlets one after the other.
fn lengths(rows: &[Vec<f64>]) -> Vec<Line> {
    let all = rows.iter().enumerate();
    vec![(
        String::new(),
        all.map(|(i, r)| [(i + 1) as f64, r[2]]).collect(),
    )]
}

fn curve(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

pub(super) static ROWS: &[RowsForm] = &[
    // mm: the bore or the height, the width (0: round) and the length.
    RowsForm {
        of: "die_outlets",
        key: "f_ana_die_outlet_rows",
        columns: 3,
        when: always,
        holds: |r| r[0] > 0.0 && r[1] >= 0.0 && r[2] > 0.0,
        rising: false,
        least: 1,
        axes: ["ana_axis_die_outlet", "ana_axis_die_length"],
        lines: lengths,
    },
    // 1/s and Pa.
    RowsForm {
        of: "measured_flow",
        key: "f_ana_measured_flow_rows",
        columns: 2,
        when: always,
        holds: |r| r[0] > 0.0 && r[1] > 0.0,
        rising: true,
        least: 2,
        axes: ["ana_axis_shear_rate", "ana_axis_shear_stress"],
        lines: curve,
    },
];

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
    when: fn(&Settings) -> bool,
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
        when,
    }
}

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
    when: fn(&Settings) -> bool,
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when,
    }
}

fn is(s: &Settings, what: &str) -> bool {
    s.chosen("what") == what
}
/// Does the liquid follow its shear there? The formulas of the others are for plain ones.
fn follows(s: &Settings) -> bool {
    is(s, "opening") || is(s, "outlets")
}
fn is_plain(s: &Settings) -> bool {
    !follows(s)
}
fn powers(s: &Settings) -> bool {
    follows(s) && s.chosen("law") == "powers"
}
fn melt(s: &Settings) -> bool {
    follows(s) && s.chosen("law") == "melt"
}
fn opening(s: &Settings) -> bool {
    is(s, "opening")
}
fn round(s: &Settings) -> bool {
    opening(s) && s.chosen("shape") == "round"
}
fn flat(s: &Settings) -> bool {
    opening(s) && s.chosen("shape") != "round"
}
fn flow_known(s: &Settings) -> bool {
    is(s, "outlets") || is(s, "thread") || (opening(s) && s.chosen("known") == "flow")
}
fn pressure_known(s: &Settings) -> bool {
    opening(s) && s.chosen("known") == "pressure"
}
fn screw(s: &Settings) -> bool {
    is(s, "screw")
}
fn thread(s: &Settings) -> bool {
    is(s, "thread")
}

pub static DIES: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Dies and Screws",
        family: Family::Flow,
        question: "map_ask_dies",
        command: "ana_case_dies",
        prompt: "prompt_ana_case_dies",
        basis: Basis::Numbers,
        loads: Some(|l| l.is_form(DIE_OUTLETS.id) || l.is_form(MEASURED_FLOW.id)),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "pressure")),
            SensorKind::Form(Watched::new(ID, "flow")),
            SensorKind::Form(Watched::new(ID, "rate")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        choice(
            "what",
            "f_ana_dies_what",
            &["opening", "outlets", "screw", "thread"],
            &[
                "ana_dies_opening",
                "ana_dies_outlets",
                "ana_dies_screw",
                "ana_dies_thread",
            ],
            always,
        ),
        choice(
            "law",
            "f_ana_flow_shear",
            &["powers", "melt", "measured"],
            &["ana_shear_powers", "ana_shear_melt", "ana_shear_measured"],
            follows,
        ),
        // Pa·sⁿ and Pa.
        number(
            "factor",
            "f_ana_shear_factor",
            Q::Real,
            [20_000.0, 1e-6, 1e12],
            powers,
        ),
        number(
            "exponent",
            "f_ana_shear_exponent",
            Q::Real,
            [0.4, 0.1, 2.0],
            powers,
        ),
        number(
            "yields",
            "f_ana_shear_yields",
            Q::Real,
            [0.0, 0.0, 1e9],
            powers,
        ),
        number(
            "rest",
            "f_ana_shear_rest",
            Q::Real,
            [5000.0, 1e-6, 1e12],
            melt,
        ),
        number(
            "limit",
            "f_ana_shear_limit",
            Q::Real,
            [25_000.0, 1e-3, 1e9],
            melt,
        ),
        number(
            "melt_exponent",
            "f_ana_dies_melt_exponent",
            Q::Real,
            [0.3, 0.05, 1.0],
            melt,
        ),
        choice(
            "shape",
            "f_ana_dies_shape",
            &["round", "slot", "rectangle"],
            &["ana_dies_round", "ana_dies_slot", "ana_dies_rectangle"],
            opening,
        ),
        number(
            "across",
            "f_ana_dies_across",
            Q::Length,
            [10.0, 1e-3, 1e4],
            round,
        ),
        number(
            "wide",
            "f_ana_dies_wide",
            Q::Length,
            [200.0, 1e-3, 1e5],
            flat,
        ),
        number("high", "f_ana_dies_high", Q::Length, [1.5, 1e-3, 1e4], flat),
        number(
            "long",
            "f_ana_dies_long",
            Q::Length,
            [40.0, 1e-3, 1e6],
            |s| !is(s, "outlets"),
        ),
        choice(
            "known",
            "f_ana_dies_known",
            &["flow", "pressure"],
            &["ana_dies_flow_known", "ana_dies_pressure_known"],
            opening,
        ),
        // cm³/s.
        number(
            "flow",
            "f_ana_dies_flow",
            Q::Real,
            [20.0, 1e-9, 1e9],
            flow_known,
        ),
        number(
            "pressure",
            "f_ana_dies_pressure",
            Q::Pressure,
            [10.0, 1e-9, 1e4],
            pressure_known,
        ),
        number(
            "ahead",
            "f_ana_dies_ahead",
            Q::Pressure,
            [10.0, 0.0, 1e4],
            screw,
        ),
        number(
            "barrel",
            "f_ana_dies_barrel",
            Q::Length,
            [60.0, 1.0, 1e4],
            screw,
        ),
        number(
            "deep",
            "f_ana_dies_deep",
            Q::Length,
            [3.0, 1e-3, 1e3],
            screw,
        ),
        number(
            "rises",
            "f_ana_dies_rises",
            Q::Angle,
            [17.65 * DEGREE, DEGREE, 80.0 * DEGREE],
            screw,
        ),
        number(
            "flight",
            "f_ana_dies_flight",
            Q::Length,
            [6.0, 0.0, 1e3],
            screw,
        ),
        // 1/min.
        number(
            "turns",
            "f_ana_dies_turns",
            Q::Real,
            [60.0, 1e-3, 1e5],
            screw,
        ),
        // Pa·s.
        number(
            "thick",
            "f_ana_dies_thick",
            Q::Real,
            [1000.0, 1e-6, 1e12],
            is_plain,
        ),
        // mm/s.
        number(
            "speed",
            "f_ana_dies_speed",
            Q::Real,
            [5.0, 1e-6, 1e7],
            thread,
        ),
        number(
            "drawn",
            "f_ana_dies_drawn",
            Q::Real,
            [10.0, 1.001, 1e6],
            thread,
        ),
        // kg/m³ and J/(kg·K).
        number(
            "density",
            "f_ana_fluid_density",
            Q::Real,
            [900.0, 1e-3, 1e5],
            follows,
        ),
        number(
            "capacity",
            "f_ana_fluid_capacity",
            Q::Real,
            [2300.0, 1.0, 1e5],
            follows,
        ),
    ],
    list: None,
    joints: false,
    loads: &[&DIE_OUTLETS, &MEASURED_FLOW],
    fields: &[],
    tables: &[
        TableForm {
            id: "outlets",
            name: "f_ana_die_shares",
            columns: &[
                ("ana_col_die_outlet", Q::Real),
                ("ana_col_die_size", Q::Real),
                ("ana_col_die_flow", Q::Real),
                // Percent.
                ("ana_col_die_share", Q::Real),
                // mm/s.
                ("ana_col_die_speed", Q::Real),
                ("ana_col_shear_rate", Q::Real),
                ("ana_col_shear_stress", Q::Pressure),
            ],
            of_steps: false,
        },
        TableForm {
            id: "curve",
            name: "f_ana_die_curve",
            columns: &[
                ("ana_col_shear_rate", Q::Real),
                ("ana_col_shear_stress", Q::Pressure),
                ("ana_col_shear_fit", Q::Pressure),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "loss",
            name: "f_ana_die_loss",
            x: ("ana_axis_die_flow", Q::Real),
            y: ("ana_axis_die_pressure", Q::Pressure),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "thread",
            name: "f_ana_die_thread",
            x: ("ana_axis_die_way", Q::Length),
            y: ("ana_axis_die_across", Q::Length),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("pressure", "ana_die_pressure", "Pressure", Q::Pressure),
        told("flow", "ana_die_flow", "Flow, cm\u{b3}/s", Q::Real),
        told("speed", "ana_die_speed", "Mean Speed, mm/s", Q::Real),
        told("rate", "ana_die_rate", "Shear at the Wall, 1/s", Q::Real),
        told(
            "stress",
            "ana_die_stress",
            "Shear Stress at the Wall",
            Q::Pressure,
        ),
        told("warms", "ana_die_warms", "Warmed by the Loss, K", Q::Real),
        told(
            "highest",
            "ana_die_highest",
            "Pressure with Nothing Let Out",
            Q::Pressure,
        ),
        told("force", "ana_die_force", "Pull of the Thread", Q::Force),
        told(
            "factor",
            "ana_die_factor",
            "K Found, Pa\u{b7}s\u{207f}",
            Q::Real,
        ),
        told("exponent", "ana_die_exponent", "n Found", Q::Real),
    ],
    fields: &[],
    step: None,
};
