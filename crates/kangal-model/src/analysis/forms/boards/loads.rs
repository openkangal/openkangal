// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on a board and is in it: parts, areas of copper and vias. They
//! have a place in the plane of the board instead of faces.

use super::{choice, count, number, ZERO};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// A place on the board is no further away than this, mm.
const FAR: f64 = 1e5;
/// No part is longer, mm.
const LONG: f64 = 1e4;

const X: Setting = number("x", "f_ana_board_x", Q::Length, [0.0, -FAR, FAR]);
const Y: Setting = number("y", "f_ana_board_y", Q::Length, [0.0, -FAR, FAR]);
const TURNED: Setting = number("turned", "f_ana_board_turned", Q::Angle, [0.0, -7.0, 7.0]);
const SIDE: Setting = choice(
    "side",
    "f_ana_board_side",
    &["top", "bottom"],
    &["ana_board_top", "ana_board_bottom"],
);

fn cooled_by(s: &Settings, way: &str) -> bool {
    s.chosen("cooling") == way
}

fn has_leads(s: &Settings) -> bool {
    s.chosen("joined") == "leads"
}

fn is_pulsed(s: &Settings) -> bool {
    s.chosen("runs") == "pulses"
}

/// What a part learned to ask for after files were saved with it.
pub(in crate::analysis::forms) const PART_LATER: &[&str] = &["runs"];

/// A part: an integrated circuit, a resistor, a transformer.
pub static BOARD_PART: LoadForm = LoadForm {
    id: "board_part",
    base: "Board Part",
    command: "ana_board_part",
    faces: FacesNeeded::None,
    settings: &[
        X,
        Y,
        TURNED,
        SIDE,
        number(
            "length",
            "f_ana_board_length",
            Q::Length,
            [10.0, 0.05, LONG],
        ),
        number("width", "f_ana_board_width", Q::Length, [10.0, 0.05, LONG]),
        number("height", "f_ana_board_height", Q::Length, [1.5, 0.05, LONG]),
        number("power", "f_ana_board_power", Q::Power, [0.5, 0.0, 1e5]),
        // K/W.
        number(
            "to_board",
            "f_ana_board_to_board",
            Q::Real,
            [15.0, 1e-3, 1e5],
        ),
        number("to_case", "f_ana_board_to_case", Q::Real, [10.0, 1e-3, 1e5]),
        number(
            "hottest",
            "f_ana_board_hottest",
            Q::Temperature,
            [ZERO + 125.0, 100.0, 2000.0],
        ),
        choice(
            "cooling",
            "f_ana_board_cooling",
            &["air", "sink", "wall"],
            &["ana_board_by_air", "ana_board_by_sink", "ana_board_by_wall"],
        ),
        Setting {
            when: |s| !cooled_by(s, "air"),
            ..number("filler", "f_ana_board_filler", Q::Real, [1.0, 0.0, 1e5])
        },
        Setting {
            when: |s| cooled_by(s, "sink"),
            ..number("sink", "f_ana_board_sink", Q::Real, [10.0, 1e-3, 1e5])
        },
        choice(
            "joined",
            "f_ana_board_joined",
            &["balls", "leadless", "leads", "pins", "axial"],
            &[
                "ana_board_balls",
                "ana_board_leadless",
                "ana_board_leads",
                "ana_board_pins",
                "ana_board_axial",
            ],
        ),
        // 1e-6/K.
        number(
            "expansion",
            "f_ana_board_expansion",
            Q::Real,
            [14.0, -50.0, 500.0],
        ),
        number("solder", "f_ana_board_solder", Q::Length, [0.4, 1e-3, 50.0]),
        // N/mm.
        Setting {
            when: has_leads,
            ..number("lead", "f_ana_board_lead", Q::Real, [10.0, 1e-6, 1e9])
        },
        Setting {
            when: has_leads,
            ..number("pad", "f_ana_board_pad", Q::Area, [0.3, 1e-6, 1e6])
        },
        number("mass", "f_ana_board_mass", Q::Mass, [1e-3, 0.0, 1e3]),
        choice(
            "runs",
            "f_ana_board_runs",
            &["always", "pulses"],
            &["ana_board_always", "ana_board_pulses"],
        ),
        Setting {
            when: is_pulsed,
            ..number("on", "f_ana_board_on", Q::Time, [1.0, 1e-6, 1e7])
        },
        Setting {
            when: is_pulsed,
            ..number("every", "f_ana_board_every", Q::Time, [10.0, 1e-6, 1e7])
        },
        // J/K.
        Setting {
            when: is_pulsed,
            ..number("store", "f_ana_board_store", Q::Real, [0.3, 0.0, 1e6])
        },
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_board_case",
};

/// A place where a layer has more or less copper than the rest of it.
pub static BOARD_COPPER: LoadForm = LoadForm {
    id: "board_copper",
    base: "Copper Area",
    command: "ana_board_copper",
    faces: FacesNeeded::None,
    settings: &[
        count("layer", "f_ana_board_layer", [1, 1, 64]),
        number("share", "f_ana_board_share", Q::Real, [1.0, 0.0, 1.0]),
        X,
        Y,
        TURNED,
        number(
            "length",
            "f_ana_board_area_length",
            Q::Length,
            [0.0, 0.0, LONG],
        ),
        number(
            "width",
            "f_ana_board_area_width",
            Q::Length,
            [0.0, 0.0, LONG],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_board_case",
};

/// Plated holes that carry heat through the board.
pub static BOARD_VIAS: LoadForm = LoadForm {
    id: "board_vias",
    base: "Vias",
    command: "ana_board_vias",
    faces: FacesNeeded::None,
    settings: &[
        X,
        Y,
        TURNED,
        number(
            "length",
            "f_ana_board_area_length",
            Q::Length,
            [10.0, 0.05, LONG],
        ),
        number(
            "width",
            "f_ana_board_area_width",
            Q::Length,
            [10.0, 0.05, LONG],
        ),
        count("count", "f_ana_board_via_count", [25, 1, 1_000_000]),
        number("drill", "f_ana_board_drill", Q::Length, [0.3, 0.01, 50.0]),
        number(
            "plating",
            "f_ana_board_plating",
            Q::Length,
            [0.025, 0.0, 10.0],
        ),
        // W/(m·K).
        number(
            "filling",
            "f_ana_board_filling",
            Q::Real,
            [0.0, 0.0, 2000.0],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_board_case",
};

/// Which of several bodies is the board.
pub static BOARD_BODY: LoadForm = LoadForm {
    id: "board_body",
    base: "Board",
    command: "ana_board_body",
    faces: FacesNeeded::Bodies,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_board_case",
};
