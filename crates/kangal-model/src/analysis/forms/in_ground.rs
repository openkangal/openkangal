// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a frame asks of round pipes and of bars in the ground
//! (docs/design/frame-case.md, "Pipes and bends", "In the ground").

use super::room::{choice, number};
use super::{always, LoadForm, Setting, Settings, Symbol, TableForm, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

fn has_pipes(s: &Settings) -> bool {
    s.is_on("pipes")
}

fn is_bent(s: &Settings) -> bool {
    has_pipes(s) && s.chosen("corners") == "bent"
}

pub(super) const PIPES: Setting = Setting {
    id: "pipes",
    key: "f_ana_pipes",
    takes: Takes::Switch(false),
    when: always,
};

pub(super) const CORNERS: Setting = Setting {
    when: has_pipes,
    ..choice(
        "corners",
        "f_ana_pipe_corners",
        &["bent", "stiff"],
        &["ana_corner_bent", "ana_corner_stiff"],
    )
};

/// Over the outer diameter.
pub(super) const RADIUS: Setting = Setting {
    when: is_bent,
    ..number(
        "corner_radius",
        "f_ana_corner_radius",
        Q::Real,
        [1.5, 0.6, 100.0],
    )
};

pub(super) const OPEN: Setting = Setting {
    when: has_pipes,
    ..choice(
        "pipe_ends",
        "f_ana_pipe_ends",
        &["closed", "open"],
        &["ana_pipe_closed", "ana_pipe_open"],
    )
};

pub(super) const STIFFENED: Setting = Setting {
    id: "pressure_stiffens",
    key: "f_ana_pipe_stiffened",
    takes: Takes::Switch(true),
    when: has_pipes,
};

fn is_even(s: &Settings) -> bool {
    s.chosen("soil") == "even"
}

fn is_clay(s: &Settings) -> bool {
    !is_even(s)
}

const fn of_clay(id: &'static str, key: &'static str, quantity: Q, range: [f64; 3]) -> Setting {
    Setting {
        when: is_clay,
        ..number(id, key, quantity, range)
    }
}

/// mm.
const FAR: f64 = 1e7;

/// The soil around a bar.
pub static GROUND: LoadForm = LoadForm {
    id: "ground",
    base: "Ground",
    command: "ana_ground",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "soil",
            "f_ana_soil",
            &["even", "soft_clay", "stiff_clay"],
            &["ana_soil_even", "ana_soil_soft_clay", "ana_soil_stiff_clay"],
        ),
        Setting {
            when: is_even,
            ..number("bed", "f_ana_soil_bed", Q::Real, [10.0, 0.0, 1e6])
        },
        of_clay(
            "strength",
            "f_ana_soil_strength",
            Q::Pressure,
            [0.05, 1e-5, 10.0],
        ),
        of_clay("growth", "f_ana_soil_growth", Q::Real, [0.0, 0.0, 1e3]),
        of_clay("strain", "f_ana_soil_strain", Q::Real, [0.0, 0.0, 10.0]),
        of_clay("weight", "f_ana_soil_weight", Q::Real, [8.0, 0.0, 30.0]),
        of_clay("firm", "f_ana_soil_firm", Q::Real, [0.5, 0.0, 1.0]),
        number("grip", "f_ana_soil_grip", Q::Real, [0.0, 0.0, 1e6]),
        choice(
            "up",
            "f_ana_ground_up",
            &["z", "y", "x"],
            &["ana_ground_z", "ana_ground_y", "ana_ground_x"],
        ),
        number("level", "f_ana_ground_level", Q::Length, [0.0, -FAR, FAR]),
    ],
    // Clay always holds something.
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_frame",
};

pub(super) const BENDS: TableForm = TableForm {
    id: "pipe_bends",
    name: "f_ana_pipe_bends",
    columns: &[
        ("ana_col_bar", Q::Real),
        ("ana_col_bend_radius", Q::Length),
        ("ana_col_bend_angle", Q::Angle),
        ("ana_col_bend_soft", Q::Real),
        ("ana_col_bar_moment", Q::Moment),
        ("ana_col_bar_stress", Q::Pressure),
        ("ana_col_bend_times", Q::Real),
    ],
    of_steps: false,
};

pub(super) const IN_GROUND: TableForm = TableForm {
    id: "in_ground",
    name: "f_ana_in_ground",
    columns: &[
        ("ana_col_bar", Q::Real),
        ("ana_col_ground_way", Q::Length),
        ("ana_col_ground_push", Q::Real),
        ("ana_col_ground_used", Q::Real),
    ],
    of_steps: false,
};
