// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the two kinds that follow particles have in common, the Bulk Flow
//! study and the Splashing study (docs/design/grains-and-free-surfaces.md):
//! how parts move, where particles leave, and gates that open.

use super::{always, LoadForm, Setting, Settings, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// The names of the shared loads in files.
pub const OUTLET: &str = "particle_outlet";
pub const MOVING: &str = "moving_wall";
pub const GATE: &str = "gate";

/// s; no study follows particles for longer.
pub(super) const LONGEST: f64 = 3600.0;

pub(super) const fn number(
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

pub(super) const fn count(
    id: &'static str,
    key: &'static str,
    [usual, least, most]: [u32; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

pub(super) const START: Setting = number(
    "start",
    "f_ana_particles_start",
    Q::Time,
    [0.0, 0.0, LONGEST],
);
/// 0: it never ends.
pub(super) const STOP: Setting =
    number("stop", "f_ana_particles_stop", Q::Time, [0.0, 0.0, LONGEST]);

/// Faces that take away what touches them.
pub(super) static OUTLET_LOAD: LoadForm = LoadForm {
    id: OUTLET,
    base: "Outlet",
    command: "ana_particle_outlet",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_particle_case",
};

/// The places in the choice `how`.
const TURNS: f64 = 1.0;
const SHAKES: f64 = 3.0;
const SWINGS: f64 = 4.0;

fn is_about_a_line(s: &Settings) -> bool {
    [TURNS, SWINGS].contains(&s.get("how"))
}

/// A belt, a drum, a pusher, a shaker, a flap.
pub(super) static MOVING_LOAD: LoadForm = LoadForm {
    id: MOVING,
    base: "Moving Wall",
    command: "ana_wall_motion",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "how",
            key: "f_ana_moving_how",
            takes: Takes::Choice {
                ids: &["runs", "turns", "slides", "shakes", "swings"],
                keys: &[
                    "ana_moving_runs",
                    "ana_moving_turns",
                    "ana_moving_slides",
                    "ana_moving_shakes",
                    "ana_moving_swings",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "along",
            key: "f_ana_moving_along",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_moving_x", "ana_moving_y", "ana_moving_z"],
                usual: 0,
            },
            when: |s| !is_about_a_line(s),
        },
        Setting {
            id: "about",
            key: "f_ana_moving_about",
            takes: Takes::Choice {
                ids: &["face", "x", "y", "z"],
                keys: &[
                    "ana_moving_face",
                    "ana_moving_x",
                    "ana_moving_y",
                    "ana_moving_z",
                ],
                usual: 0,
            },
            when: is_about_a_line,
        },
        Setting {
            when: |s| !is_about_a_line(s) && s.get("how") != SHAKES,
            ..number(
                "speed",
                "f_ana_moving_speed",
                Q::Velocity,
                [500.0, -1e5, 1e5],
            )
        },
        Setting {
            when: |s| s.get("how") == TURNS,
            ..number(
                "turns",
                "f_ana_moving_turns",
                Q::AngularVelocity,
                [30.0, -1e5, 1e5],
            )
        },
        Setting {
            when: |s| s.get("how") == SHAKES,
            ..number("way", "f_ana_moving_way", Q::Length, [5.0, 0.0, 1e4])
        },
        Setting {
            when: |s| s.get("how") == SHAKES,
            ..number(
                "frequency",
                "f_ana_moving_frequency",
                Q::Frequency,
                [1.0, 0.0, 1000.0],
            )
        },
        Setting {
            when: |s| s.get("how") == SWINGS,
            ..number("swing", "f_ana_moving_swing", Q::Real, [90.0, 0.1, 180.0])
        },
        Setting {
            when: |s| s.get("how") == SWINGS,
            ..number("slows", "f_ana_moving_slows", Q::Real, [0.0, 0.0, 1e6])
        },
        Setting {
            when: |s| s.get("how") != SWINGS,
            ..START
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_particle_case",
};

/// A body that is gone from some time on.
pub(super) static GATE_LOAD: LoadForm = LoadForm {
    id: GATE,
    base: "Gate",
    command: "ana_gate",
    faces: FacesNeeded::Some,
    settings: &[number(
        "opens",
        "f_ana_gate_opens",
        Q::Time,
        [1.0, 0.0, LONGEST],
    )],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_particle_case",
};
