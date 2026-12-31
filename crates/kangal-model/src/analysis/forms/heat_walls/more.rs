// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall Layers, Channel Stream, Film by Temperature and Rubbing Faces: what
//! a wall has that is not drawn, and exchanges that follow the state of the
//! wall.

use super::super::{always, LoadForm, Setting, Settings, Symbol, Takes};
use super::fluid::{is_air, CAPACITY, CONDUCTIVITY, DENSITY, PRESSURE, VISCOSITY};
use super::{choice, number, OVER_TIME, Q};
use crate::analysis::FacesNeeded;

const ROOM: f64 = 293.15;

pub(super) const LAYERS: &str = "wall_layers";

pub static WALL_LAYERS: LoadForm = LoadForm {
    id: LAYERS,
    base: "Wall Layers",
    command: "ana_wall_layers",
    faces: FacesNeeded::Some,
    settings: &[Setting {
        id: "along",
        key: "f_ana_layers_along",
        takes: Takes::Switch(true),
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};

pub(super) const FILM: &str = "film_by_temperature";

pub static FILM_BY_TEMPERATURE: LoadForm = LoadForm {
    id: FILM,
    base: "Film by Temperature",
    command: "ana_film_by_temperature",
    faces: FacesNeeded::Some,
    settings: &[number(
        "around",
        "f_ana_turn_around",
        Q::Temperature,
        [ROOM, 1.0, 5000.0],
    )],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};

fn is_steady(s: &Settings) -> bool {
    !s.is_on("over_time")
}

pub(super) const RUBBING: &str = "rubbing_faces";

pub static RUBBING_FACES: LoadForm = LoadForm {
    id: RUBBING,
    base: "Rubbing Faces",
    command: "ana_rubbing_faces",
    faces: FacesNeeded::Some,
    settings: &[
        number("friction", "f_ana_rub_friction", Q::Real, [0.3, 0.0, 10.0]),
        OVER_TIME,
        Setting {
            when: is_steady,
            ..number(
                "pressing",
                "f_ana_rub_pressing",
                Q::Pressure,
                [1.0, 0.0, 1e5],
            )
        },
        // m/s
        Setting {
            when: is_steady,
            ..number("speed", "f_ana_rub_speed", Q::Real, [1.0, 0.0, 1e4])
        },
    ],
    idle_without: &["friction"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};

fn is_given(s: &Settings) -> bool {
    s.chosen("film_from") == "given"
}

/// Channel Stream: a fluid that grows warmer or colder along a bore.
pub static CHANNEL_STREAM: LoadForm = LoadForm {
    id: "channel_stream",
    base: "Channel Stream",
    command: "ana_channel_stream",
    faces: FacesNeeded::Some,
    settings: &[
        // kg/s
        number("flow", "f_ana_stream_flow", Q::Real, [0.02, 1e-9, 1e6]),
        number(
            "enters",
            "f_ana_stream_enters",
            Q::Temperature,
            [ROOM, 1.0, 5000.0],
        ),
        choice(
            "toward",
            "f_ana_stream_toward",
            &["x", "y", "z", "neg_x", "neg_y", "neg_z"],
            &[
                "ana_toward_x",
                "ana_toward_y",
                "ana_toward_z",
                "ana_toward_neg_x",
                "ana_toward_neg_y",
                "ana_toward_neg_z",
            ],
        ),
        choice(
            "film_from",
            "f_ana_stream_film_from",
            &["formula", "given"],
            &["ana_stream_formula", "ana_stream_given"],
        ),
        Setting {
            when: is_given,
            ..number(
                "film",
                "f_ana_stream_film",
                Q::HeatTransfer,
                [5000.0, 0.0, 1e7],
            )
        },
        Setting {
            when: |s| !is_given(s),
            ..number("bore", "f_ana_stream_bore", Q::Length, [8.0, 1e-3, 1e5])
        },
        choice(
            "fluid",
            "f_ana_wall_fluid",
            &["air", "own", "water"],
            &["ana_medium_air", "ana_medium_own", "ana_medium_water"],
        ),
        Setting {
            when: |s| is_air(s) && s.chosen("fluid") == "air",
            ..PRESSURE
        },
        DENSITY,
        VISCOSITY,
        CONDUCTIVITY,
        CAPACITY,
    ],
    idle_without: &["film"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};
