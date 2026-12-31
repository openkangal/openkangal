// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound Through a Panel study: what one or two endless flat panels keep
//! back, by formulas (docs/design/sound.md, "Through a panel").

use super::{number, AIR_PRESSURE, AIR_WARMTH, DENSITY, MEDIUM, SPEED, WATER_WARMTH};
use crate::analysis::forms::{
    always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "sound_through";

fn is_double(s: &Settings) -> bool {
    s.is_on("double")
}

/// Is the first panel stiff against bending?
fn is_stiff(s: &Settings) -> bool {
    !s.is_on("limp")
}

pub static SOUND_THROUGH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Sound Through a Panel",
        family: Family::Sound,
        question: "map_ask_sound_through",
        command: "ana_case_sound_through",
        prompt: "prompt_ana_case_sound_through",
        basis: Basis::Own,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "rated")),
            SensorKind::Form(Watched::new(ID, "critical")),
            SensorKind::Form(Watched::new(ID, "rings")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        MEDIUM,
        AIR_WARMTH,
        AIR_PRESSURE,
        WATER_WARMTH,
        DENSITY,
        SPEED,
        number(
            "thickness",
            "f_ana_panel_thickness",
            Q::Length,
            [1.0, 1e-3, 1e4],
        ),
        number(
            "panel_density",
            "f_ana_panel_density",
            Q::Density,
            [7850.0, 1.0, 30_000.0],
        ),
        Setting {
            id: "limp",
            key: "f_ana_panel_limp",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: is_stiff,
            ..number(
                "young",
                "f_ana_panel_young",
                Q::Pressure,
                [210_000.0, 1e-3, 2e6],
            )
        },
        Setting {
            when: is_stiff,
            ..number("poisson", "f_ana_panel_poisson", Q::Real, [0.3, 0.0, 0.49])
        },
        Setting {
            when: is_stiff,
            ..number("loss", "f_ana_panel_loss", Q::Real, [0.01, 0.0, 0.9])
        },
        Setting {
            id: "double",
            key: "f_ana_panel_double",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: is_double,
            ..number("gap", "f_ana_panel_gap", Q::Length, [100.0, 0.1, 1e4])
        },
        Setting {
            when: is_double,
            ..number(
                "second_thickness",
                "f_ana_panel_second_thickness",
                Q::Length,
                [1.0, 1e-3, 1e4],
            )
        },
        Setting {
            when: is_double,
            ..number(
                "second_density",
                "f_ana_panel_second_density",
                Q::Density,
                [7850.0, 1.0, 30_000.0],
            )
        },
        Setting {
            id: "comes",
            key: "f_ana_panel_comes",
            takes: Takes::Choice {
                ids: &["square", "slanted", "most_sides", "all_sides"],
                keys: &[
                    "ana_panel_square",
                    "ana_panel_slanted",
                    "ana_panel_most_sides",
                    "ana_panel_all_sides",
                ],
                usual: 2,
            },
            when: |s| !is_double(s),
        },
        Setting {
            when: |s| !is_double(s) && s.chosen("comes") == "slanted",
            ..number(
                "angle",
                "f_ana_panel_angle",
                Q::Angle,
                [0.785_398_163_397, 0.0, 1.55],
            )
        },
    ],
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "bands",
        name: "f_ana_panel_bands",
        columns: &[
            ("ana_col_sound_frequency", Q::Frequency),
            ("ana_col_kept_back", Q::Level),
        ],
        of_steps: false,
    }],
    charts: &[ChartForm {
        id: "bands",
        name: "f_ana_panel_chart",
        x: ("ana_col_sound_frequency", Q::Frequency),
        y: ("ana_col_kept_back", Q::Level),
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
            "rated",
            "ana_panel_rated",
            "Rated Sound Reduction",
            Q::Level,
        ),
        told(
            "critical",
            "ana_panel_critical",
            "Critical Frequency",
            Q::Frequency,
        ),
        told(
            "rings",
            "ana_panel_rings",
            "Panels Against Each Other",
            Q::Frequency,
        ),
    ],
    fields: &[],
    step: None,
};
