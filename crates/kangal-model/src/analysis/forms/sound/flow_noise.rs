// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Noise study: how loud a fan, a free jet or a pipe with flow is, by
//! published estimates (docs/design/flow-noise.md).

use super::number;
use crate::analysis::forms::{
    always, ChartForm, Moves, Setting, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, Settings};
use crate::units::Quantity as Q;

const ID: &str = "flow_noise";

fn is_fan(s: &Settings) -> bool {
    s.chosen("source") == "fan"
}

fn is_jet(s: &Settings) -> bool {
    s.chosen("source") == "jet"
}

const fn of_fan(id: &'static str, key: &'static str, quantity: Q, limits: [f64; 3]) -> Setting {
    Setting {
        when: is_fan,
        ..number(id, key, quantity, limits)
    }
}

const fn of_jet(id: &'static str, key: &'static str, quantity: Q, limits: [f64; 3]) -> Setting {
    Setting {
        when: is_jet,
        ..number(id, key, quantity, limits)
    }
}

pub static FLOW_NOISE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Flow Noise",
        family: Family::Sound,
        question: "map_ask_flow_noise",
        command: "ana_case_flow_noise",
        prompt: "prompt_ana_case_flow_noise",
        basis: Basis::Own,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "level_a")),
            SensorKind::Form(Watched::new(ID, "power_level")),
            SensorKind::Form(Watched::new(ID, "power_level_a")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "source",
            key: "f_ana_flow_source",
            takes: Takes::Choice {
                ids: &["fan", "jet", "pipe"],
                keys: &["ana_flow_fan", "ana_flow_jet", "ana_flow_pipe"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "fan",
            key: "f_ana_flow_fan_kind",
            takes: Takes::Choice {
                ids: &[
                    "backward",
                    "forward",
                    "radial",
                    "vane_axial",
                    "tube_axial",
                    "propeller",
                ],
                keys: &[
                    "ana_fan_backward",
                    "ana_fan_forward",
                    "ana_fan_radial",
                    "ana_fan_vane_axial",
                    "ana_fan_tube_axial",
                    "ana_fan_propeller",
                ],
                usual: 0,
            },
            when: is_fan,
        },
        of_fan("flow", "f_ana_flow_flow", Q::Real, [1.0, 1e-4, 1e4]),
        of_fan(
            "rise",
            "f_ana_flow_rise",
            Q::SoundPressure,
            [250.0, 1.0, 5e4],
        ),
        of_fan(
            "fan_diameter",
            "f_ana_flow_fan_diameter",
            Q::Length,
            [500.0, 10.0, 2e4],
        ),
        Setting {
            when: |s| is_fan(s) && s.chosen("fan") == "vane_axial",
            ..number("hub", "f_ana_flow_hub", Q::Real, [0.5, 0.1, 0.95])
        },
        Setting {
            id: "blades",
            key: "f_ana_flow_blades",
            takes: Takes::Count {
                usual: 10,
                least: 1,
                most: 200,
            },
            when: is_fan,
        },
        of_fan(
            "speed",
            "f_ana_flow_speed",
            Q::AngularVelocity,
            [1500.0, 10.0, 2e5],
        ),
        of_fan(
            "efficiency",
            "f_ana_flow_efficiency",
            Q::Real,
            [100.0, 1.0, 100.0],
        ),
        Setting {
            id: "both_ends",
            key: "f_ana_flow_both_ends",
            takes: Takes::Switch(true),
            when: is_fan,
        },
        of_jet(
            "jet_diameter",
            "f_ana_flow_jet_diameter",
            Q::Length,
            [20.0, 0.1, 1e4],
        ),
        of_jet(
            "jet_velocity",
            "f_ana_flow_jet_velocity",
            Q::Velocity,
            [200_000.0, 1e3, 2e6],
        ),
        of_jet(
            "jet_temperature",
            "f_ana_flow_jet_temperature",
            Q::Temperature,
            [293.15, 150.0, 3000.0],
        ),
        Setting {
            when: |s| s.chosen("source") == "pipe",
            ..number("section", "f_ana_noise_section", Q::Area, [1e4, 1.0, 1e8])
        },
        Setting {
            when: |s| s.chosen("source") == "pipe",
            ..number(
                "pipe_velocity",
                "f_ana_flow_pipe_velocity",
                Q::Velocity,
                [10_000.0, 100.0, 1e5],
            )
        },
        Setting {
            when: |s| s.chosen("source") != "pipe",
            ..number(
                "distance",
                "f_ana_flow_distance",
                Q::Length,
                [1000.0, 10.0, 1e6],
            )
        },
        Setting {
            id: "floor",
            key: "f_ana_flow_floor",
            takes: Takes::Switch(true),
            when: |s| s.chosen("source") != "pipe",
        },
    ],
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "bands",
            name: "f_ana_flow_bands",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_col_power_level", Q::Level),
                ("ana_sound_level", Q::Level),
                ("ana_col_as_heard", Q::Level),
            ],
            of_steps: false,
        },
        TableForm {
            id: "tones",
            name: "f_ana_flow_tones",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_col_power_level", Q::Level),
                ("ana_sound_level", Q::Level),
                ("ana_col_as_heard", Q::Level),
            ],
            of_steps: false,
        },
    ],
    charts: &[ChartForm {
        id: "bands",
        name: "f_ana_flow_chart",
        x: ("ana_col_sound_frequency", Q::Frequency),
        y: ("ana_sound_level", Q::Level),
        logarithmic: [true, false],
    }],
    moves: Moves::Loaded,
    sized: false,
    list: None,
    joints: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "power_level",
            "ana_flow_power_level",
            "Sound Power Level",
            Q::Level,
        ),
        told(
            "power_level_a",
            "ana_flow_power_level_a",
            "Sound Power Level As Heard",
            Q::Level,
        ),
        told("level", "ana_flow_level", "Level", Q::Level),
        told("level_a", "ana_flow_level_a", "Level As Heard", Q::Level),
        told(
            "uncertainty",
            "ana_flow_uncertainty",
            "Uncertainty",
            Q::Level,
        ),
    ],
    fields: &[],
    step: None,
};
