// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cables: what one wire brings into another, what a shield lets in, and what a wave does
//! to a wire (docs/design/waves-over-time.md, "Cables"). A study of numbers alone.

use super::{always, choice, count, number, Q};
use crate::analysis::forms::{
    ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;

const ID: &str = "cables";

const fn asked(of: Setting, when: fn(&Settings) -> bool) -> Setting {
    Setting { when, ..of }
}

const fn length(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Length, [usual, 1e-3, 1e7])
}

/// ohm.
const fn resistor(id: &'static str, key: &'static str) -> Setting {
    number(id, key, Q::Resistance, [50.0, 1e-3, 1e9])
}

const fn plain(id: &'static str, key: &'static str, limits: [f64; 3]) -> Setting {
    number(id, key, Q::Real, limits)
}

fn is_beside(s: &Settings) -> bool {
    s.chosen("what") == "beside"
}

fn is_over_metal(s: &Settings) -> bool {
    s.chosen("what") != "shield"
}

fn has_tube(s: &Settings) -> bool {
    !is_over_metal(s) && s.chosen("shield") == "tube"
}

fn has_braid(s: &Settings) -> bool {
    !is_over_metal(s) && s.chosen("shield") == "braid"
}

fn has_pulse(s: &Settings, id: &str) -> bool {
    is_beside(s) && s.chosen("pulse") == id
}

pub static CABLES: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Cables",
        family: Family::Electric,
        question: "map_ask_cables",
        command: "ana_case_cables",
        prompt: "prompt_ana_case_cables",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "highest")),
            SensorKind::Form(Watched::new(ID, "near")),
            SensorKind::Form(Watched::new(ID, "far")),
        ],
        first_sensors: 3,
        ..PLAIN
    },
    settings: &[
        choice(
            "what",
            "f_ana_cables_what",
            &["beside", "shield", "wave"],
            &["ana_cables_beside", "ana_cables_shield", "ana_cables_wave"],
        ),
        length("length", "f_ana_cables_length", 2000.0),
        asked(length("radius", "f_ana_cables_radius", 0.4), is_over_metal),
        asked(length("height", "f_ana_cables_height", 20.0), is_over_metal),
        asked(
            length("other_radius", "f_ana_cables_other_radius", 0.4),
            is_beside,
        ),
        asked(
            length("other_height", "f_ana_cables_other_height", 20.0),
            is_beside,
        ),
        asked(
            number("apart", "f_ana_cables_apart", Q::Length, [10.0, 0.0, 1e7]),
            is_beside,
        ),
        resistor("here", "f_ana_cables_here"),
        resistor("there", "f_ana_cables_there"),
        asked(resistor("other_here", "f_ana_cables_other_here"), is_beside),
        asked(
            resistor("other_there", "f_ana_cables_other_there"),
            is_beside,
        ),
        asked(
            choice(
                "pulse",
                "f_ana_cables_pulse",
                &["ramp", "discharge", "surge", "surge_current", "table"],
                &[
                    "ana_cables_ramp",
                    "ana_cables_discharge",
                    "ana_cables_surge",
                    "ana_cables_surge_current",
                    "ana_cables_table",
                ],
            ),
            is_beside,
        ),
        asked(
            number(
                "ramp_to",
                "f_ana_cables_ramp_to",
                Q::Voltage,
                [1.0, -1e7, 1e7],
            ),
            |s| has_pulse(s, "ramp"),
        ),
        asked(
            plain("rise", "f_ana_cables_rise", [400.0, 1e-3, 1e9]),
            |s| has_pulse(s, "ramp"),
        ),
        asked(
            number(
                "charged",
                "f_ana_cables_charged",
                Q::Voltage,
                [4000.0, -1e5, 1e5],
            ),
            |s| has_pulse(s, "discharge"),
        ),
        asked(
            number(
                "surge",
                "f_ana_cables_surge_to",
                Q::Voltage,
                [1000.0, -1e7, 1e7],
            ),
            |s| has_pulse(s, "surge"),
        ),
        asked(
            number(
                "surge_current",
                "f_ana_cables_surge_current_to",
                Q::Current,
                [500.0, -1e7, 1e7],
            ),
            |s| has_pulse(s, "surge_current"),
        ),
        Setting {
            id: "table",
            key: "f_ana_cables_table",
            takes: Takes::Table {
                x: "ana_axis_wave_nanoseconds",
                y: "ana_axis_cables_volts",
            },
            when: |s| has_pulse(s, "table"),
        },
        asked(
            choice(
                "shield",
                "f_ana_cables_shield",
                &["tube", "braid"],
                &["ana_cables_tube", "ana_cables_braid"],
            ),
            |s| !is_over_metal(s),
        ),
        asked(length("inner", "f_ana_cables_inner", 1.5), has_tube),
        asked(length("wall", "f_ana_cables_wall", 0.1), has_tube),
        // mohm/m.
        asked(
            plain("steady", "f_ana_cables_steady", [10.0, 1e-6, 1e6]),
            has_braid,
        ),
        asked(length("wire", "f_ana_cables_wire", 0.1), has_braid),
        // nH/m; 0: a braid without holes.
        asked(
            plain("holes", "f_ana_cables_holes", [0.0, 0.0, 1e6]),
            has_braid,
        ),
        // ohm mm²/m.
        asked(
            plain(
                "resistivity",
                "f_ana_cables_resistivity",
                [0.0172, 1e-4, 1e3],
            ),
            |s| !is_over_metal(s),
        ),
        asked(
            number(
                "on_shield",
                "f_ana_cables_on_shield",
                Q::Current,
                [1.0, 1e-9, 1e7],
            ),
            |s| !is_over_metal(s),
        ),
        // V/m.
        asked(
            plain("strength", "f_ana_cables_strength", [1.0, 1e-9, 1e7]),
            |s| s.chosen("what") == "wave",
        ),
        number("from", "f_ana_cables_from", Q::Frequency, [1e4, 1e-3, 1e12]),
        number("to", "f_ana_cables_to", Q::Frequency, [1e7, 1e-3, 1e12]),
        count("points", "f_ana_wave_points", [200, 2, 5000], always),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "cables_wires",
        name: "f_ana_cables_wires",
        columns: &[
            ("ana_col_cables_wire", Q::Real),
            ("ana_col_cables_impedance", Q::Resistance),
            ("ana_col_cables_inductance", Q::Real),
            ("ana_col_cables_capacitance", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "cables_frequency",
            name: "f_ana_cables_frequency",
            x: ("ana_axis_cables_frequency", Q::Frequency),
            y: ("ana_axis_cables_volts", Q::Voltage),
            logarithmic: [true; 2],
        },
        ChartForm {
            id: "cables_time",
            name: "f_ana_cables_time",
            x: ("ana_axis_wave_nanoseconds", Q::Real),
            y: ("ana_axis_cables_volts", Q::Voltage),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "highest",
            "ana_cables_highest",
            "Highest Voltage over the Frequencies",
            Q::Voltage,
        ),
        told(
            "near",
            "ana_cables_near",
            "Highest at the Near End over Time",
            Q::Voltage,
        ),
        told(
            "far",
            "ana_cables_far",
            "Highest at the Far End over Time",
            Q::Voltage,
        ),
    ],
    fields: &[],
    step: None,
};
