// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curing study: how warm a laminate gets inside while it cures, and when it sets.

use super::{asked, chart, length, warmth};
use crate::analysis::forms::room::{choice, number};
use crate::analysis::forms::{Moves, Setting, Settings, StudyForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "curing";

fn is_typed(s: &Settings) -> bool {
    s.chosen("law") == "typed"
}

fn holds_twice(s: &Settings) -> bool {
    s.get("hold_two") > 0.0
}

const fn of_law(id: &'static str, key: &'static str, range: [f64; 3]) -> Setting {
    asked(number(id, key, Q::Real, range), is_typed)
}

const TIME: (&str, Q) = ("ana_axis_curing_time", Q::Time);

pub static CURING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Curing",
        family: Family::Heat,
        question: "map_ask_curing",
        command: "ana_case_curing",
        prompt: "prompt_ana_case_curing",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "above")),
            SensorKind::Form(Watched::new(ID, "cured")),
            SensorKind::Form(Watched::new(ID, "sets_at")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        length("thickness", "f_ana_curing_thickness", 10.0, 1e-3),
        number("fibres", "f_ana_curing_fibres", Q::Real, [60.0, 0.0, 95.0]),
        number(
            "density",
            "f_ana_curing_density",
            Q::Density,
            [1580.0, 1.0, 1e5],
        ),
        // J/(kg K) and W/(m K).
        number(
            "capacity",
            "f_ana_curing_capacity",
            Q::Real,
            [900.0, 1.0, 1e5],
        ),
        number(
            "conducts",
            "f_ana_curing_conducts",
            Q::Real,
            [0.5, 1e-3, 1e3],
        ),
        number(
            "resin_density",
            "f_ana_curing_resin_density",
            Q::Density,
            [1260.0, 1.0, 1e5],
        ),
        // kJ per kg of resin: an example, to be asked of the maker.
        number("heat", "f_ana_curing_heat", Q::Real, [450.0, 0.0, 1e4]),
        choice(
            "law",
            "f_ana_curing_law",
            &["epoxy_3501", "typed"],
            &["ana_curing_epoxy", "ana_curing_typed"],
        ),
        // 1/s and kJ/mol.
        of_law("a1", "f_ana_curing_a1", [0.0, 0.0, 1e30]),
        of_law("e1", "f_ana_curing_e1", [0.0, 0.0, 1e3]),
        of_law("a2", "f_ana_curing_a2", [0.0, 0.0, 1e30]),
        of_law("e2", "f_ana_curing_e2", [0.0, 0.0, 1e3]),
        of_law("m", "f_ana_curing_m", [1.0, 0.0, 10.0]),
        of_law("n", "f_ana_curing_n", [1.0, 0.01, 10.0]),
        warmth("room", "f_ana_curing_room", 293.15),
        // K a minute.
        number("rate", "f_ana_curing_rate", Q::Real, [2.0, 1e-3, 1e3]),
        warmth("warm_one", "f_ana_curing_warm_one", 390.15),
        number(
            "hold_one",
            "f_ana_curing_hold_one",
            Q::Time,
            [3600.0, 0.0, 1e6],
        ),
        // 0: there is no second one.
        number(
            "hold_two",
            "f_ana_curing_hold_two",
            Q::Time,
            [7200.0, 0.0, 1e6],
        ),
        asked(
            warmth("warm_two", "f_ana_curing_warm_two", 450.15),
            holds_twice,
        ),
        warmth("glass_raw", "f_ana_curing_glass_raw", 263.15),
        warmth("glass_cured", "f_ana_curing_glass_cured", 463.15),
        number(
            "glass_bend",
            "f_ana_curing_glass_bend",
            Q::Real,
            [0.4, 0.01, 1.0],
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[],
    charts: &[
        chart(
            "warmth",
            "f_ana_curing_warmth_chart",
            TIME,
            ("ana_axis_curing_warmth", Q::Temperature),
        ),
        chart(
            "cured",
            "f_ana_curing_cured_chart",
            TIME,
            ("ana_axis_curing_cured", Q::Real),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "above",
            "ana_curing_above",
            "Middle over the Oven at Most",
            Q::TemperatureDifference,
        ),
        told(
            "hottest",
            "ana_curing_hottest",
            "Hottest in the Middle",
            Q::Temperature,
        ),
        told(
            "cured",
            "ana_curing_cured",
            "Cured at the End in %",
            Q::Real,
        ),
        told(
            "sets_at",
            "ana_curing_sets_at",
            "Temperature at Which It Sets",
            Q::Temperature,
        ),
        told(
            "sets_when",
            "ana_curing_sets_when",
            "Time When It Sets",
            Q::Time,
        ),
    ],
    fields: &[],
    step: None,
};
