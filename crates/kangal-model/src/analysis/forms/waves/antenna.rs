// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna study: what an antenna takes in, and where it sends it.

use super::ports::{is_port, of_faces, DRIVEN, LEVELS, PAIRS, PAIR_LEVELS, PHASES, TOGETHER};
use super::{always, choice, count, has_values, number, Q};
use super::{ACCURACY, AROUND, FROM, PHASE, POINTS, POWER, REFER, SHOWN, SHOWN_AT, TO};
use super::{
    BALANCE, BY_MASS, LOST, MODES, PARAMETERS, TISSUE, WAVE_GAP, WAVE_MATERIAL, WAVE_PORT,
    WAVE_WALL,
};
use crate::analysis::forms::{
    ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use kangal_matdata::{Needs, StudyKind as Needing};

const ID: &str = "antenna";
const SIDES: &[&str] = &["open", "along", "across", "ground"];
const SIDE_KEYS: &[&str] = &[
    "ana_antenna_side_open",
    "ana_antenna_side_along",
    "ana_antenna_side_across",
    "ana_antenna_side_ground",
];

const fn side(id: &'static str, key: &'static str) -> Setting {
    choice(id, key, SIDES, SIDE_KEYS)
}

fn has_near(s: &Settings) -> bool {
    s.chosen("near") != "none"
}

fn has_way(s: &Settings) -> bool {
    matches!(s.chosen("near"), "line" | "plane")
}

fn has_emission(s: &Settings) -> bool {
    s.count("emission") > 0
}

fn has_pulses(s: &Settings) -> bool {
    has_emission(s) && s.chosen("signal") == "pulses"
}

const fn when(when: fn(&Settings) -> bool, own: Setting) -> Setting {
    Setting { when, ..own }
}

fn has_rows(s: &Settings) -> bool {
    s.count("first_count") > 1 || s.count("second_count") > 1
}

const fn of_rows(own: Setting) -> Setting {
    Setting {
        when: has_rows,
        ..own
    }
}

const HALF_TURN: f64 = std::f64::consts::PI;

pub static ANTENNA: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Antenna",
        family: Family::Electric,
        question: "map_ask_antenna",
        command: "ana_case_antenna",
        prompt: "prompt_ana_case_antenna",
        basis: Basis::Own,
        loads: Some(|l| is_port(l) || of_faces(l)),
        needs_load: Some((is_port, "ana_missing_wave_port")),
        has_values,
        needing: |_| Some(Needs::of(Needing::Waves)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "gain")),
            SensorKind::Form(Watched::new(ID, "least_back")),
            SensorKind::Form(Watched::new(ID, "least_back_at")),
            SensorKind::Form(Watched::new(ID, "back")),
            SensorKind::Form(Watched::new(ID, "efficiency")),
            SensorKind::Form(Watched::new(ID, "resistance")),
            SensorKind::Form(Watched::new(ID, "reactance")),
            SensorKind::Form(Watched::new(ID, "by_mass")),
            SensorKind::Form(Watched::new(ID, "margin")),
        ],
        first_sensors: 3,
        refines: true,
        ..PLAIN
    },
    settings: &[
        FROM,
        TO,
        POINTS,
        ACCURACY,
        AROUND,
        number(
            "distance",
            "f_ana_antenna_distance",
            Q::Real,
            [0.2, 0.05, 5.0],
        ),
        side("low_x", "f_ana_antenna_low_x"),
        side("low_y", "f_ana_antenna_low_y"),
        side("low_z", "f_ana_antenna_low_z"),
        SHOWN_AT,
        DRIVEN,
        POWER,
        PHASE,
        REFER,
        // Of the pattern.
        number(
            "plane",
            "f_ana_antenna_plane",
            Q::Angle,
            [0.0, -HALF_TURN, HALF_TURN],
        ),
        choice(
            "split",
            "f_ana_antenna_split",
            &["whole", "directions", "turns"],
            &[
                "ana_antenna_split_whole",
                "ana_antenna_split_directions",
                "ana_antenna_split_turns",
            ],
        ),
        Setting {
            when: |s| s.chosen("split") == "directions",
            ..number(
                "wanted",
                "f_ana_antenna_wanted",
                Q::Angle,
                [0.0, -HALF_TURN, HALF_TURN],
            )
        },
        // Many of them.
        count(
            "first_count",
            "f_ana_antenna_first_count",
            [1, 1, 200],
            always,
        ),
        count(
            "second_count",
            "f_ana_antenna_second_count",
            [1, 1, 200],
            always,
        ),
        of_rows(choice(
            "rows_in",
            "f_ana_antenna_rows_in",
            &["xy", "yz", "zx"],
            &[
                "ana_antenna_rows_xy",
                "ana_antenna_rows_yz",
                "ana_antenna_rows_zx",
            ],
        )),
        Setting {
            when: |s| s.count("first_count") > 1,
            ..number(
                "first_apart",
                "f_ana_antenna_first_apart",
                Q::Length,
                [75.0, 1e-6, 1e7],
            )
        },
        Setting {
            when: |s| s.count("second_count") > 1,
            ..number(
                "second_apart",
                "f_ana_antenna_second_apart",
                Q::Length,
                [75.0, 1e-6, 1e7],
            )
        },
        of_rows(number(
            "to_theta",
            "f_ana_antenna_to_theta",
            Q::Angle,
            [0.0, 0.0, HALF_TURN],
        )),
        of_rows(number(
            "to_phi",
            "f_ana_antenna_to_phi",
            Q::Angle,
            [0.0, -HALF_TURN, HALF_TURN],
        )),
        of_rows(choice(
            "taper",
            "f_ana_antenna_taper",
            &["even", "lobes"],
            &["ana_antenna_taper_even", "ana_antenna_taper_lobes"],
        )),
        Setting {
            when: |s| has_rows(s) && s.chosen("taper") == "lobes",
            // dB
            ..number("lobes", "f_ana_antenna_lobes", Q::Real, [25.0, 15.0, 80.0])
        },
        // Where it seems to stand; 0: not asked.
        number(
            "cone",
            "f_ana_antenna_cone",
            Q::Angle,
            [0.0, 0.0, 0.5 * HALF_TURN],
        ),
        // The field near it.
        choice(
            "near",
            "f_ana_antenna_near",
            &["none", "line", "plane", "ball"],
            &[
                "ana_antenna_near_none",
                "ana_antenna_near_line",
                "ana_antenna_near_plane",
                "ana_antenna_near_ball",
            ],
        ),
        when(
            has_way,
            choice(
                "near_axis",
                "f_ana_antenna_near_axis",
                &["x", "y", "z"],
                &[
                    "ana_antenna_near_x",
                    "ana_antenna_near_y",
                    "ana_antenna_near_z",
                ],
            ),
        ),
        when(
            has_near,
            number(
                "near_from",
                "f_ana_antenna_near_from",
                Q::Length,
                [500.0, -1e7, 1e7],
            ),
        ),
        when(
            has_way,
            number(
                "near_size",
                "f_ana_antenna_near_size",
                Q::Length,
                [500.0, 0.0, 1e7],
            ),
        ),
        when(
            has_near,
            count(
                "near_count",
                "f_ana_antenna_near_count",
                [21, 2, 61],
                always,
            ),
        ),
        TISSUE,
        // What is sent at a distance, against a limit.
        count("emission", "f_ana_antenna_emission", [0, 0, 200], always),
        when(
            has_emission,
            number(
                "emission_distance",
                "f_ana_antenna_emission_distance",
                Q::Length,
                [3000.0, 1.0, 1e7],
            ),
        ),
        when(
            has_emission,
            choice(
                "ground",
                "f_ana_antenna_ground",
                &["free", "ground"],
                &["ana_antenna_ground_free", "ana_antenna_ground_below"],
            ),
        ),
        when(
            has_emission,
            choice(
                "signal",
                "f_ana_antenna_signal",
                &["power", "pulses"],
                &["ana_antenna_signal_power", "ana_antenna_signal_pulses"],
            ),
        ),
        when(
            has_pulses,
            number(
                "pulse_height",
                "f_ana_antenna_pulse_height",
                Q::Voltage,
                [1.0, 1e-9, 1e6],
            ),
        ),
        when(
            has_pulses,
            number(
                "pulse_repeats",
                "f_ana_antenna_pulse_repeats",
                Q::WaveFrequency,
                [0.1, 1e-9, 1e3],
            ),
        ),
        // ns.
        when(
            has_pulses,
            number(
                "pulse_wide",
                "f_ana_antenna_pulse_wide",
                Q::Real,
                [5.0, 1e-6, 1e9],
            ),
        ),
        when(
            has_pulses,
            number(
                "pulse_rise",
                "f_ana_antenna_pulse_rise",
                Q::Real,
                [0.5, 1e-6, 1e9],
            ),
        ),
        when(
            has_emission,
            Setting {
                id: "limited",
                key: "f_ana_antenna_limited",
                takes: Takes::Switch(false),
                when: always,
            },
        ),
        // Typed by who needs it: no limit of a standard stands here.
        Setting {
            id: "limit",
            key: "f_ana_antenna_limit",
            takes: Takes::Table {
                x: "ana_axis_megahertz",
                y: "ana_axis_field_level",
            },
            when: |s| has_emission(s) && s.is_on("limited"),
        },
    ],
    list: None,
    joints: false,
    loads: &[&WAVE_PORT, &WAVE_GAP, &WAVE_WALL, &WAVE_MATERIAL],
    // They are those of the resonator.
    fields: &[],
    tables: &[
        TableForm {
            id: "antenna_sent",
            name: "f_ana_antenna_sent",
            columns: &[
                ("ana_col_wave_port", Q::Real),
                ("ana_col_antenna_directivity", Q::Real),
                ("ana_col_antenna_gain", Q::Real),
                ("ana_col_antenna_realised", Q::Real),
                ("ana_col_antenna_from_z", Q::Angle),
                ("ana_col_antenna_from_x", Q::Angle),
                ("ana_col_antenna_width", Q::Angle),
                ("ana_col_antenna_front_to_back", Q::Level),
                ("ana_col_antenna_axial_ratio", Q::Level),
            ],
            of_steps: true,
        },
        TableForm {
            id: "antenna_split",
            name: "f_ana_antenna_split_table",
            columns: &[
                ("ana_col_wave_port", Q::Real),
                ("ana_col_antenna_unwanted", Q::Level),
            ],
            of_steps: false,
        },
        TableForm {
            id: "antenna_rows",
            name: "f_ana_antenna_rows",
            columns: &[
                ("ana_col_wave_port", Q::Real),
                ("ana_col_antenna_directivity", Q::Real),
                ("ana_col_antenna_gain", Q::Real),
                ("ana_col_antenna_from_z", Q::Angle),
                ("ana_col_antenna_from_x", Q::Angle),
                ("ana_col_antenna_first_width", Q::Angle),
                ("ana_col_antenna_first_lobe", Q::Level),
                ("ana_col_antenna_second_width", Q::Angle),
                ("ana_col_antenna_second_lobe", Q::Level),
            ],
            of_steps: false,
        },
        TableForm {
            id: "antenna_alike",
            name: "f_ana_antenna_alike",
            columns: &[
                ("ana_col_antenna_one", Q::Real),
                ("ana_col_antenna_other", Q::Real),
                ("ana_col_antenna_alike", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "antenna_centre",
            name: "f_ana_antenna_centre",
            columns: &[
                ("ana_col_wave_port", Q::Real),
                ("ana_col_wave_x", Q::Length),
                ("ana_col_wave_y", Q::Length),
                ("ana_col_wave_z", Q::Length),
                ("ana_col_antenna_rest", Q::Angle),
            ],
            of_steps: false,
        },
        TableForm {
            id: "antenna_near",
            name: "f_ana_antenna_near_table",
            columns: &[
                ("ana_col_wave_x", Q::Length),
                ("ana_col_wave_y", Q::Length),
                ("ana_col_wave_z", Q::Length),
                // V/m and A/m.
                ("ana_col_antenna_near_electric", Q::Real),
                ("ana_col_antenna_near_magnetic", Q::Real),
                ("ana_col_antenna_near_flow", Q::HeatFlux),
            ],
            of_steps: false,
        },
        BY_MASS,
        TableForm {
            id: "antenna_skin",
            name: "f_ana_antenna_skin",
            columns: &[
                ("ana_col_wave_port", Q::Real),
                ("ana_col_antenna_skin_flow", Q::HeatFlux),
            ],
            of_steps: false,
        },
        BALANCE,
        TOGETHER,
        PARAMETERS,
        PAIRS,
        MODES,
        LOST,
    ],
    charts: &[
        LEVELS,
        PHASES,
        PAIR_LEVELS,
        ChartForm {
            id: "antenna_input",
            name: "f_ana_antenna_input",
            y: ("ana_col_wave_impedance", Q::Resistance),
            ..LEVELS
        },
        ChartForm {
            id: "antenna_pattern",
            name: "f_ana_antenna_pattern",
            x: ("ana_col_antenna_angle", Q::Angle),
            // Over an antenna that sends evenly everywhere.
            y: ("ana_col_antenna_gain", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "antenna_near_line",
            name: "f_ana_antenna_near_line",
            x: ("ana_col_antenna_near_from", Q::Length),
            y: ("ana_col_antenna_near_electric", Q::Real),
            logarithmic: [false, true],
        },
        ChartForm {
            id: "antenna_emission",
            name: "f_ana_antenna_emission_chart",
            x: ("ana_col_wave_frequency", Q::WaveFrequency),
            // dB over 1 µV/m.
            y: ("ana_axis_field_level", Q::Real),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "antenna_parts",
            name: "f_ana_antenna_parts",
            x: ("ana_col_antenna_angle", Q::Angle),
            y: ("ana_col_antenna_gain", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "antenna_rows_pattern",
            name: "f_ana_antenna_rows_pattern",
            x: ("ana_col_antenna_angle", Q::Angle),
            y: ("ana_col_antenna_gain", Q::Real),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        // In dBi: dB over an antenna that sends evenly everywhere.
        told("gain", "ana_antenna_gain", "Gain", Q::Real),
        told(
            "least_back",
            "ana_wave_least_back",
            "Least Reflection",
            Q::Level,
        ),
        told(
            "least_back_at",
            "ana_wave_least_back_at",
            "Frequency of Least Reflection",
            Q::WaveFrequency,
        ),
        told("back", "ana_wave_back", "Reflection", Q::Level),
        told(
            "efficiency",
            "ana_antenna_efficiency",
            "Efficiency",
            Q::Real,
        ),
        told(
            "resistance",
            "ana_antenna_resistance",
            "Input Resistance",
            Q::Resistance,
        ),
        told(
            "reactance",
            "ana_antenna_reactance",
            "Input Reactance",
            Q::Resistance,
        ),
        told("by_mass", "ana_wave_by_mass", "Power by Mass", Q::Real),
        // dB below the limit; less than 0: above it.
        told(
            "margin",
            "ana_antenna_margin",
            "Emission Below the Limit",
            Q::Real,
        ),
    ],
    fields: SHOWN,
    step: None,
};
