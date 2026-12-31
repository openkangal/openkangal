// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft Not Round study: the speeds at which a shaft with a flat, a keyway or
//! two poles swings up by itself, and how its weight shakes it twice a turn
//! (docs/design/uneven-shaft.md).

use super::{always, ChartForm, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{Restraint, SensorKind};
use crate::units::Quantity as Q;

const ID: &str = "uneven_shaft";
/// 1/min.
const FASTEST: f64 = 1e6;

const fn number(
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

pub static UNEVEN_SHAFT: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Shaft Not Round",
        family: Family::Vibration,
        question: "map_ask_uneven_shaft",
        command: "ana_case_uneven_shaft",
        prompt: "prompt_ana_case_uneven_shaft",
        held: Held::Must,
        restraints: Restraint::is_of_rotor,
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "running_growth")),
            SensorKind::Form(Watched::new(ID, "band_from")),
            SensorKind::Form(Watched::new(ID, "running_twice")),
            SensorKind::Mass,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        number(
            "running",
            "f_ana_ush_running",
            Q::AngularVelocity,
            [3000.0, 1.0, FASTEST],
        ),
        number(
            "most",
            "f_ana_ush_most",
            Q::AngularVelocity,
            [10_000.0, 1.0, FASTEST],
        ),
        Setting {
            id: "steps",
            key: "f_ana_ush_steps",
            takes: Takes::Count {
                usual: 60,
                least: 10,
                most: 500,
            },
            when: always,
        },
        number("pull", "f_ana_ush_pull", Q::Acceleration, [9.81, 0.0, 1e4]),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "bands",
        name: "f_ana_ush_bands",
        columns: &[
            ("ana_col_ush_from", Q::AngularVelocity),
            ("ana_col_ush_to", Q::AngularVelocity),
            ("ana_col_ush_doubles", Q::Time),
            ("ana_col_ush_at", Q::AngularVelocity),
        ],
        of_steps: false,
    }],
    charts: &[
        ChartForm {
            id: "twice",
            name: "f_ana_ush_twice_chart",
            x: ("ana_axis_ush_speed", Q::AngularVelocity),
            y: ("ana_axis_ush_twice", Q::Length),
            logarithmic: [false, true],
        },
        ChartForm {
            id: "growth",
            name: "f_ana_ush_growth_chart",
            x: ("ana_axis_ush_speed", Q::AngularVelocity),
            y: ("ana_axis_ush_growth", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Swinging,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told(
            "running_growth",
            "ana_ush_running_growth",
            "Growth at Running Speed",
            Q::Real,
        ),
        told(
            "band_from",
            "ana_ush_band_from",
            "Swings Up From",
            Q::AngularVelocity,
        ),
        told(
            "band_to",
            "ana_ush_band_to",
            "Swings Up To",
            Q::AngularVelocity,
        ),
        told(
            "running_twice",
            "ana_ush_running_twice",
            "Swing Twice a Turn",
            Q::Length,
        ),
        told("running_sag", "ana_ush_running_sag", "Sag", Q::Length),
        told(
            "weight_speed",
            "ana_ush_weight_speed",
            "Speed Weight Shakes It",
            Q::AngularVelocity,
        ),
        told(
            "off_round",
            "ana_ush_off_round",
            "Difference of Stiffness",
            Q::Real,
        ),
        told("mass", "ana_rotor_mass", "Rotor Mass", Q::Mass),
    ],
    fields: &[],
    step: None,
};
