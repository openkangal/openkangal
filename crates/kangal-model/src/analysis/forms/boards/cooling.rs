// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuit Board study: how warm the parts of a circuit board get, and how long their
//! solder lives (docs/design/boards.md).

use super::{choice, count, number, switch, ZERO};
use super::{BOARD_BODY, BOARD_COPPER, BOARD_EVENT, BOARD_PART, BOARD_VIAS};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::forms::{
    ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice};
use crate::analysis::kinds::{Basis, Family, Kind, Shows, FILM_FEED};
use crate::analysis::{SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, ROOM_TEMPERATURE};

const ID: &str = "board";

/// The solders of the study, by their names in files.
pub const BOARD_ALLOYS: &[&str] = &["sac305", "sac205", "sac105", "tin_silver", "tin_lead"];

const SHARE: [f64; 2] = [0.0, 1.0];

fn conducts(m: &Material) -> bool {
    m.full_data().conductivity_at(ROOM_TEMPERATURE).is_ok()
}

fn joins(s: &Settings) -> bool {
    s.is_on("life")
}

fn in_chamber(s: &Settings) -> bool {
    joins(s) && s.chosen("cycle") == "chamber"
}

fn by_events(s: &Settings) -> bool {
    joins(s) && s.chosen("cycle") == "events"
}

fn one_cycle(s: &Settings) -> bool {
    joins(s) && !by_events(s)
}

fn judges_holes(s: &Settings) -> bool {
    joins(s) && s.is_on("holes")
}

const fn of_holes(setting: Setting) -> Setting {
    Setting {
        when: judges_holes,
        ..setting
    }
}

pub static BOARD: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Circuit Board",
        family: Family::Heat,
        question: "map_ask_board",
        command: "ana_case_board",
        prompt: "prompt_ana_case_board",
        basis: Basis::Own,
        loads: Some(|l| {
            let own = [&BOARD_PART, &BOARD_COPPER, &BOARD_VIAS, &BOARD_BODY];
            own.iter().any(|f| l.is_form(f.id)) || l.is_form(BOARD_EVENT.id)
        }),
        needs_load: Some((|l| l.is_form(BOARD_PART.id), "ana_missing_board_part")),
        has_values: conducts,
        needing: |_| {
            Some(Needs::reading(&[
                Property::Density,
                Property::Conductivity,
                Property::HeatCapacity,
                Property::Expansion,
            ]))
        },
        feeds: &[
            Feed {
                choice: FeedChoice::Whole,
                ..FILM_FEED
            },
            COURSE_FEED,
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "hottest")),
            SensorKind::Form(Watched::new(ID, "margin")),
            SensorKind::Form(Watched::new(ID, "years")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        count("layers", "f_ana_board_layers", [4, 1, 64]),
        number("foil", "f_ana_board_foil", Q::Length, [0.035, 1e-3, 5.0]),
        number(
            "outer",
            "f_ana_board_outer",
            Q::Real,
            [0.3, SHARE[0], SHARE[1]],
        ),
        Setting {
            when: |s| s.count("layers") > 2,
            ..number(
                "inner",
                "f_ana_board_inner",
                Q::Real,
                [0.9, SHARE[0], SHARE[1]],
            )
        },
        Setting {
            when: |s| s.count("layers") > 2,
            ..choice(
                "inner_are",
                "f_ana_board_inner_are",
                &["planes", "tracks"],
                &["ana_board_planes", "ana_board_tracks"],
            )
        },
        // W/(m·K).
        number("along", "f_ana_board_along", Q::Real, [0.8, 1e-3, 5000.0]),
        choice(
            "air",
            "f_ana_board_air",
            &["upright", "level", "blown", "film"],
            &[
                "ana_board_upright",
                "ana_board_level",
                "ana_board_blown",
                "ana_board_film",
            ],
        ),
        number(
            "around",
            "f_ana_board_around",
            Q::Temperature,
            [ZERO + 25.0, 150.0, 1500.0],
        ),
        Setting {
            when: |s| s.chosen("air") == "blown",
            ..number(
                "speed",
                "f_ana_board_speed",
                Q::Velocity,
                [1000.0, 1.0, 1e5],
            )
        },
        Setting {
            when: |s| s.chosen("air") == "film",
            ..number(
                "film",
                "f_ana_board_film",
                Q::HeatTransfer,
                [10.0, 0.0, 1e6],
            )
        },
        number(
            "emissivity",
            "f_ana_board_emissivity",
            Q::Real,
            [0.9, 0.0, 1.0],
        ),
        number(
            "wall",
            "f_ana_board_wall",
            Q::Temperature,
            [ZERO + 40.0, 50.0, 1500.0],
        ),
        switch("life", "f_ana_board_life", false),
        Setting {
            when: joins,
            ..choice(
                "alloy",
                "f_ana_board_alloy",
                BOARD_ALLOYS,
                &[
                    "ana_board_sac305",
                    "ana_board_sac205",
                    "ana_board_sac105",
                    "ana_board_tin_silver",
                    "ana_board_tin_lead",
                ],
            )
        },
        Setting {
            when: joins,
            ..choice(
                "cycle",
                "f_ana_board_cycle",
                &["power", "chamber", "events"],
                &[
                    "ana_board_on_and_off",
                    "ana_board_chamber",
                    "ana_board_events",
                ],
            )
        },
        Setting {
            when: in_chamber,
            ..number(
                "low",
                "f_ana_board_low",
                Q::Temperature,
                [ZERO, 50.0, 1500.0],
            )
        },
        Setting {
            when: in_chamber,
            ..number(
                "high",
                "f_ana_board_high",
                Q::Temperature,
                [ZERO + 100.0, 50.0, 1500.0],
            )
        },
        // Minutes.
        Setting {
            when: one_cycle,
            ..number("dwell", "f_ana_board_dwell", Q::Real, [480.0, 0.01, 1e7])
        },
        Setting {
            when: one_cycle,
            ..number("per_day", "f_ana_board_per_day", Q::Real, [1.0, 1e-6, 1e5])
        },
        Setting {
            when: joins,
            ..number("years", "f_ana_board_years", Q::Real, [10.0, 0.0, 1e4])
        },
        Setting {
            when: by_events,
            ..choice(
                "course",
                "f_ana_board_course",
                &["none", "table"],
                &["ana_board_no_course", "ana_board_course_table"],
            )
        },
        Setting {
            when: |s| by_events(s) && s.chosen("course") == "table",
            ..number(
                "course_times",
                "f_ana_board_course_times",
                Q::Real,
                [1.0, 1e-6, 1e9],
            )
        },
        Setting {
            when: joins,
            ..switch("holes", "f_ana_board_holes", false)
        },
        // 1e-6/K through the board, below and above the soft point.
        of_holes(number(
            "swells",
            "f_ana_board_swells",
            Q::Real,
            [65.0, 1e-3, 5000.0],
        )),
        of_holes(number(
            "swells_hot",
            "f_ana_board_swells_hot",
            Q::Real,
            [260.0, 1e-3, 5000.0],
        )),
        of_holes(number(
            "soft",
            "f_ana_board_soft",
            Q::Temperature,
            [ZERO + 130.0, 150.0, 1500.0],
        )),
        of_holes(number(
            "through",
            "f_ana_board_through",
            Q::Pressure,
            [3500.0, 1.0, 1e6],
        )),
        of_holes(number(
            "gathers",
            "f_ana_board_gathers",
            Q::Real,
            [1.0, 1.0, 20.0],
        )),
        of_holes(number(
            "scatter",
            "f_ana_board_scatter",
            Q::Real,
            [4.0, 0.5, 50.0],
        )),
    ],
    list: None,
    joints: false,
    loads: &[
        &BOARD_PART,
        &BOARD_COPPER,
        &BOARD_VIAS,
        &BOARD_BODY,
        &BOARD_EVENT,
    ],
    fields: &[],
    tables: &[
        TableForm {
            id: "parts",
            name: "f_ana_board_parts",
            columns: &[
                ("ana_col_board_part", Q::Real),
                ("ana_col_board_power", Q::Power),
                ("ana_col_board_junction", Q::Temperature),
                ("ana_col_board_hottest", Q::Temperature),
                ("ana_col_board_margin", Q::TemperatureDifference),
                ("ana_col_board_case", Q::Temperature),
                ("ana_col_board_under", Q::Temperature),
                ("ana_col_board_down", Q::Power),
            ],
            of_steps: false,
        },
        TableForm {
            id: "solder",
            name: "f_ana_board_solder_life",
            columns: &[
                ("ana_col_board_part", Q::Real),
                // Without a unit.
                ("ana_col_board_strain", Q::Real),
                ("ana_col_board_half", Q::Real),
                ("ana_col_board_first", Q::Real),
                ("ana_col_board_years", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "events",
            name: "f_ana_board_event_list",
            columns: &[
                ("ana_col_board_place", Q::Real),
                ("ana_col_board_event", Q::Real),
                ("ana_col_board_times", Q::Real),
                ("ana_col_board_strain", Q::Real),
                ("ana_col_board_half", Q::Real),
                ("ana_col_board_worn", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "lasts",
            name: "f_ana_board_lasts",
            columns: &[
                ("ana_col_board_place", Q::Real),
                ("ana_col_board_fails", Q::Real),
                ("ana_col_board_worn", Q::Real),
                ("ana_col_board_years", Q::Real),
                ("ana_col_board_half_years", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "used",
            name: "f_ana_board_limits",
            columns: &[
                ("ana_col_board_place", Q::Real),
                ("ana_col_board_what", Q::Real),
                ("ana_col_board_share", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "ways",
            name: "f_ana_board_ways",
            columns: &[
                ("ana_col_board_way", Q::Real),
                ("ana_col_board_heat", Q::Power),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "failures",
            name: "f_ana_board_failures",
            x: ("ana_axis_ageing_years", Q::Real),
            y: ("ana_axis_board_failed", Q::Real),
            logarithmic: [true, false],
        },
        ChartForm {
            id: "pulses",
            name: "f_ana_board_pulse_chart",
            x: ("ana_axis_board_time", Q::Time),
            y: ("ana_axis_board_junction", Q::Temperature),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "hottest",
            "ana_board_hottest_junction",
            "Hottest Junction",
            Q::Temperature,
        ),
        told(
            "margin",
            "ana_board_margin",
            "Smallest Margin",
            Q::TemperatureDifference,
        ),
        told(
            "board",
            "ana_board_hottest_board",
            "Hottest Place of the Board",
            Q::Temperature,
        ),
        told(
            "power",
            "ana_board_all_power",
            "Power of all Parts",
            Q::Power,
        ),
        told("years", "ana_board_shortest", "Life of the Solder", Q::Real),
        told(
            "years_one",
            "ana_board_years_one",
            "Years until 1 % fail",
            Q::Real,
        ),
        told(
            "years_ten",
            "ana_board_years_ten",
            "Years until 10 % fail",
            Q::Real,
        ),
        told(
            "years_half",
            "ana_board_years_half",
            "Years until half fail",
            Q::Real,
        ),
    ],
    fields: &[Shown::Temperature],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::forms::Filled;
    use crate::material::builtin;

    #[test]
    fn rows_come_with_what_they_belong_to() {
        let usual = Filled::usual(&BOARD);
        let asked = |f: &Filled<StudyForm>| f.settings.asked().count();
        let plain = asked(&usual);
        let life = usual.with("life", 1.0).unwrap();
        assert_eq!(asked(&life), plain + 6);
        let chamber = life.with("cycle", 1.0).unwrap();
        assert_eq!(asked(&chamber), plain + 8);
        // The solder, what a cycle is, the years, the course and the holes.
        let events = life.with("cycle", 2.0).unwrap();
        assert_eq!(asked(&events), plain + 5);
        assert_eq!(asked(&events.with("course", 1.0).unwrap()), plain + 6);
        assert_eq!(asked(&events.with("holes", 1.0).unwrap()), plain + 11);
        assert_eq!(asked(&usual.with("layers", 2.0).unwrap()), plain - 2);
        assert!(conducts(&builtin("FR-4 laminate").unwrap()));
    }
}
