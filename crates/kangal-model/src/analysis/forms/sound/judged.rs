// SPDX-License-Identifier: AGPL-3.0-or-later
//! Judged Sound study: how a sound is felt: its loudness, sharpness, roughness
//! and tones (docs/design/heard-sound.md).

use super::number;
use crate::analysis::forms::{
    always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::SOUNDING_FEED;
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{SensorKind, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "judged_sound";

const fn choice(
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

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

/// `of`, asked for of a recording.
const fn recorded(of: Setting) -> Setting {
    Setting {
        when: is_recorded,
        ..of
    }
}

fn is_recorded(s: &Settings) -> bool {
    s.chosen("source") == "recording"
}

fn is_calibrated(s: &Settings) -> bool {
    is_recorded(s) && s.chosen("full") == "calibrator"
}

fn has_pulses(s: &Settings) -> bool {
    is_recorded(s) && s.chosen("speed") == "pulses"
}

fn has_power(s: &Settings) -> bool {
    is_recorded(s) && s.is_on("power")
}

fn has_hours(s: &Settings) -> bool {
    s.get("hours") > 0.0
}

/// What the study asks for since it can judge recordings.
const LATER: &[&str] = &["hours", "lines"];

pub static JUDGED_SOUND: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Judged Sound",
        family: Family::Sound,
        question: "map_ask_judged_sound",
        command: "ana_case_judged_sound",
        prompt: "prompt_ana_case_judged_sound",
        basis: Basis::Solutions,
        has_values: |_| true,
        feeds: &[SOUNDING_FEED],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "loudness")),
            SensorKind::Form(Watched::new(ID, "level_a")),
            SensorKind::Form(Watched::new(ID, "sharpness")),
            SensorKind::Form(Watched::new(ID, "roughness")),
        ],
        first_sensors: 3,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        choice(
            "source",
            "f_ana_judged_source",
            &["study", "table", "recording"],
            &[
                "ana_judged_study",
                "ana_judged_table",
                "ana_judged_recording",
            ],
        ),
        Setting {
            id: "table",
            key: "f_ana_judged_pressure",
            takes: Takes::Table {
                x: "ana_axis_time",
                y: "ana_axis_pascal",
            },
            when: |s| s.chosen("source") == "table",
        },
        Setting {
            id: "place",
            key: "f_ana_judged_place",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 100,
            },
            when: |s| s.chosen("source") == "study",
        },
        Setting {
            when: |s| s.chosen("source") == "study",
            ..choice(
                "played",
                "f_ana_judged_played",
                &["run_up", "steady"],
                &["ana_judged_run_up", "ana_judged_steady"],
            )
        },
        Setting {
            when: |s| s.chosen("source") == "study" && s.chosen("played") == "steady",
            ..number(
                "frequency",
                "f_ana_judged_frequency",
                Q::Frequency,
                [0.0, 0.0, 20_000.0],
            )
        },
        Setting {
            when: |s| s.chosen("source") == "study",
            ..number("length", "f_ana_judged_length", Q::Time, [4.0, 0.5, 60.0])
        },
        choice(
            "field",
            "f_ana_judged_field",
            &["free", "diffuse"],
            &["ana_judged_free", "ana_judged_diffuse"],
        ),
        recorded(count("channel", "f_ana_judged_channel", [1, 1, 64])),
        recorded(choice(
            "full",
            "f_ana_judged_full",
            &["typed", "calibrator"],
            &["ana_judged_typed", "ana_judged_calibrator"],
        )),
        Setting {
            when: |s| is_recorded(s) && s.chosen("full") == "typed",
            ..number("full_pa", "f_ana_judged_full_pa", Q::Real, [0.0, 0.0, 1e6])
        },
        Setting {
            when: is_calibrated,
            ..number(
                "cal_level",
                "f_ana_judged_cal_level",
                Q::Level,
                [94.0, 60.0, 140.0],
            )
        },
        Setting {
            when: is_calibrated,
            ..number(
                "cal_from",
                "f_ana_judged_cal_from",
                Q::Time,
                [0.0, 0.0, 1e5],
            )
        },
        Setting {
            when: is_calibrated,
            ..number("cal_to", "f_ana_judged_cal_to", Q::Time, [5.0, 0.0, 1e5])
        },
        recorded(number(
            "cut_from",
            "f_ana_judged_cut_from",
            Q::Time,
            [0.0, 0.0, 1e5],
        )),
        recorded(number(
            "cut_to",
            "f_ana_judged_cut_to",
            Q::Time,
            [0.0, 0.0, 1e5],
        )),
        recorded(number(
            "low",
            "f_ana_judged_low",
            Q::Frequency,
            [0.0, 0.0, 2e4],
        )),
        recorded(number(
            "high",
            "f_ana_judged_high",
            Q::Frequency,
            [0.0, 0.0, 1e5],
        )),
        recorded(choice(
            "speed",
            "f_ana_judged_speed",
            &["none", "pulses", "table"],
            &[
                "ana_judged_no_speed",
                "ana_judged_pulses",
                "ana_judged_speeds",
            ],
        )),
        Setting {
            when: has_pulses,
            ..count("pulse_channel", "f_ana_judged_pulse_channel", [2, 1, 64])
        },
        Setting {
            when: has_pulses,
            ..count("per_turn", "f_ana_judged_per_turn", [1, 1, 1000])
        },
        Setting {
            id: "speeds",
            key: "f_ana_judged_speed_table",
            takes: Takes::Table {
                x: "ana_axis_time",
                y: "ana_axis_turns_a_minute",
            },
            when: |s| is_recorded(s) && s.chosen("speed") == "table",
        },
        Setting {
            when: |s| is_recorded(s) && s.chosen("speed") != "none",
            ..count("highest", "f_ana_judged_highest", [10, 1, 200])
        },
        Setting {
            id: "power",
            key: "f_ana_judged_power",
            takes: Takes::Switch(false),
            when: is_recorded,
        },
        Setting {
            when: has_power,
            ..number(
                "surface",
                "f_ana_judged_surface",
                Q::Real,
                [10.0, 0.01, 1e6],
            )
        },
        Setting {
            when: has_power,
            ..number("silent", "f_ana_judged_silent", Q::Level, [0.0, 0.0, 200.0])
        },
        Setting {
            when: has_power,
            ..number(
                "swallowed",
                "f_ana_judged_swallowed",
                Q::Real,
                [0.0, 0.0, 1e6],
            )
        },
        number("hours", "f_ana_judged_hours", Q::Real, [0.0, 0.0, 24.0]),
        Setting {
            when: has_hours,
            ..number(
                "day_limit",
                "f_ana_judged_day_limit",
                Q::Level,
                [85.0, 60.0, 120.0],
            )
        },
        Setting {
            when: has_hours,
            ..number(
                "day_step",
                "f_ana_judged_day_step",
                Q::Level,
                [3.0, 3.0, 6.0],
            )
        },
        choice(
            "lines",
            "f_ana_judged_lines",
            &["tones", "noise"],
            &["ana_judged_lines_tones", "ana_judged_lines_noise"],
        ),
    ],
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "tones",
            name: "f_ana_judged_tones",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_sound_level", Q::Level),
                ("ana_col_over_noise", Q::Level),
                ("ana_col_prominence", Q::Level),
                ("ana_col_stands_out", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "bands",
            name: "f_ana_judged_bands",
            columns: &[
                ("ana_col_sound_frequency", Q::Frequency),
                ("ana_col_mean_level", Q::Level),
                ("ana_col_highest_level", Q::Level),
            ],
            of_steps: false,
        },
        TableForm {
            id: "orders",
            name: "f_ana_judged_orders",
            columns: &[
                ("ana_col_tone_order", Q::Real),
                ("ana_col_highest_level", Q::Level),
                ("ana_col_at_speed", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "loudness",
            name: "f_ana_judged_loudness_chart",
            x: ("ana_col_seconds", Q::Time),
            y: ("ana_col_loudness", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "levels",
            name: "f_ana_judged_levels_chart",
            x: ("ana_col_seconds", Q::Time),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "specific",
            name: "f_ana_judged_specific_chart",
            x: ("ana_col_bark", Q::Real),
            y: ("ana_col_specific", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "spectrum",
            name: "f_ana_judged_spectrum_chart",
            x: ("ana_col_sound_frequency", Q::Frequency),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "roughness",
            name: "f_ana_judged_roughness_chart",
            x: ("ana_col_seconds", Q::Time),
            y: ("ana_col_roughness", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "orders",
            name: "f_ana_judged_orders_chart",
            x: ("ana_col_at_speed", Q::Real),
            y: ("ana_sound_level", Q::Level),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: false,
    list: None,
    joints: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("loudness", "ana_judged_loudness", "Loudness", Q::Real),
        told("phon", "ana_judged_phon", "Loudness Level", Q::Real),
        told("loudest", "ana_judged_loudest", "Highest Loudness", Q::Real),
        told("sharpness", "ana_judged_sharpness", "Sharpness", Q::Real),
        told("roughness", "ana_judged_roughness", "Roughness", Q::Real),
        told(
            "roughness_passed",
            "ana_judged_roughness_passed",
            "Roughness Passed",
            Q::Real,
        ),
        told(
            "fluctuation",
            "ana_judged_fluctuation",
            "Fluctuation",
            Q::Real,
        ),
        told("beats", "ana_judged_beats", "Beats", Q::Frequency),
        told("bother", "ana_judged_bother", "Annoyance", Q::Real),
        told("level", "ana_judged_level", "Mean Level", Q::Level),
        told(
            "level_a",
            "ana_judged_level_a",
            "Mean Level As Heard",
            Q::Level,
        ),
        told("level_b", "ana_judged_level_b", "Mean Level B", Q::Level),
        told("level_c", "ana_judged_level_c", "Mean Level C", Q::Level),
        told(
            "fast_max",
            "ana_judged_fast_max",
            "Highest Level As Heard",
            Q::Level,
        ),
        told(
            "slow_max",
            "ana_judged_slow_max",
            "Highest Level Slow",
            Q::Level,
        ),
        told(
            "passed_10",
            "ana_judged_passed_10",
            "Level Passed 10 %",
            Q::Level,
        ),
        told(
            "passed_50",
            "ana_judged_passed_50",
            "Level Passed 50 %",
            Q::Level,
        ),
        told(
            "passed_90",
            "ana_judged_passed_90",
            "Level Passed 90 %",
            Q::Level,
        ),
        told("event", "ana_judged_event", "Level in One Second", Q::Level),
        told("peak_c", "ana_judged_peak_c", "Peak Level C", Q::Level),
        told(
            "prominent",
            "ana_judged_prominent",
            "Tones That Stand Out",
            Q::Real,
        ),
        told(
            "power_level",
            "ana_judged_power_level",
            "Power Level",
            Q::Level,
        ),
        told(
            "power_silent",
            "ana_judged_power_silent",
            "Taken Off for Silence",
            Q::Level,
        ),
        told(
            "power_walls",
            "ana_judged_power_walls",
            "Taken Off for Walls",
            Q::Level,
        ),
        told("dose", "ana_judged_dose", "Dose of a Day", Q::Real),
        told(
            "day_level",
            "ana_judged_day_level",
            "Level of the Day",
            Q::Level,
        ),
    ],
    fields: &[],
    step: None,
};
