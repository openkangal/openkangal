// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grating Orders study: how much light the fine grooves of a face send into
//! each order. Numbers alone: no body.

use super::{choice, number, over, table};
use crate::analysis::forms::{Moves, Setting, Settings, StudyForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "light_grating";
const DEGREE: f64 = std::f64::consts::PI / 180.0;

fn is_bars(s: &Settings) -> bool {
    s.chosen("outline") == "bars"
}

pub static LIGHT_GRATING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Grating Orders",
        family: Family::Light,
        question: "map_ask_light_grating",
        command: "ana_case_light_grating",
        prompt: "prompt_ana_case_light_grating",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "on")),
            SensorKind::Form(Watched::new(ID, "back")),
            SensorKind::Form(Watched::new(ID, "taken")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // nm.
        number("main", "f_ana_light_main", Q::Real, [550.0, 1.0, 1e7]),
        number(
            "angle",
            "f_ana_grating_angle",
            Q::Angle,
            [0.0, -89.0 * DEGREE, 89.0 * DEGREE],
        ),
        // µm.
        number("period", "f_ana_grating_period", Q::Real, [1.0, 1e-4, 1e4]),
        number("deep", "f_ana_grating_deep", Q::Real, [0.5, 0.0, 1e4]),
        choice(
            "outline",
            "f_ana_grating_outline",
            &["bars", "saw", "tooth", "round"],
            &[
                "ana_grating_bars",
                "ana_grating_saw",
                "ana_grating_tooth",
                "ana_grating_round",
            ],
        ),
        Setting {
            when: is_bars,
            // Percent.
            ..number("filled", "f_ana_grating_filled", Q::Real, [50.0, 1.0, 99.0])
        },
        number(
            "before",
            "f_ana_light_before_index",
            Q::Real,
            [1.0, 1.0, 10.0],
        ),
        number("behind", "f_ana_grating_index", Q::Real, [1.5, 0.01, 10.0]),
        number(
            "behind_loss",
            "f_ana_grating_loss",
            Q::Real,
            [0.0, 0.0, 20.0],
        ),
        // Of either sign.
        Setting {
            id: "order",
            key: "f_ana_grating_order",
            takes: Takes::Number {
                quantity: Q::Real,
                usual: 1.0,
                least: -40.0,
                most: 40.0,
            },
            when: crate::analysis::forms::always,
        },
        Setting {
            id: "over_colours",
            key: "f_ana_grating_over_colours",
            takes: Takes::Switch(false),
            when: crate::analysis::forms::always,
        },
        Setting {
            when: |s| s.is_on("over_colours"),
            ..number(
                "short",
                "f_ana_light_chart_from",
                Q::Real,
                [400.0, 1.0, 1e7],
            )
        },
        Setting {
            when: |s| s.is_on("over_colours"),
            ..number("long", "f_ana_light_chart_to", Q::Real, [800.0, 1.0, 1e7])
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[table(
        "orders",
        "f_ana_grating_orders",
        &[
            ("ana_col_light_order", Q::Real),
            ("ana_col_angle_back", Q::Angle),
            ("ana_col_angle_on", Q::Angle),
            // Percent, across the plane of the light and in it.
            ("ana_col_back_across", Q::Real),
            ("ana_col_back_within", Q::Real),
            ("ana_col_on_across", Q::Real),
            ("ana_col_on_within", Q::Real),
        ],
    )],
    charts: &[over(
        "colours",
        "f_ana_grating_colours",
        ("ana_axis_wave", Q::Real),
        ("ana_axis_light_share", Q::Real),
    )],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    // Percent.
    numbers: &[
        told("on", "ana_grating_on", "Order Through, %", Q::Real),
        told("back", "ana_grating_back", "Order Back, %", Q::Real),
        told("taken", "ana_grating_taken", "Light Kept, %", Q::Real),
        told("sure", "ana_grating_sure", "Shares Sure to, %", Q::Real),
    ],
    fields: &[],
    step: None,
};
