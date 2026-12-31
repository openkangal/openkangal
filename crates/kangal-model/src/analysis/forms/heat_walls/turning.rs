// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning Surface: a disc, a shaft, a gap or a bore whose film follows from
//! its speed and the fluid beside it.

use super::fluid::{is_air, CAPACITY, CONDUCTIVITY, DENSITY, FLUID, PRESSURE, VISCOSITY};
use super::{choice, number, OVER_TIME, Q};
use crate::analysis::forms::turning_axis::{AT_X, AT_Y, AT_Z, AXIS};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;

/// 20 °C.
const ROOM: f64 = 293.15;

pub(super) fn is_bore(s: &Settings) -> bool {
    s.chosen("shape") == "bore"
}

pub(super) fn is_steady(s: &Settings) -> bool {
    !s.is_on("over_time")
}

fn has_gap(s: &Settings) -> bool {
    matches!(s.chosen("shape"), "facing" | "gap")
}

pub(super) const ID: &str = "turning_surface";

pub static TURNING_SURFACE: LoadForm = LoadForm {
    id: ID,
    base: "Turning Surface",
    command: "ana_turning_surface",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "shape",
            "f_ana_turn_shape",
            &["disc", "facing", "shaft", "gap", "bore"],
            &[
                "ana_turn_disc",
                "ana_turn_facing",
                "ana_turn_shaft",
                "ana_turn_gap",
                "ana_turn_bore",
            ],
        ),
        Setting {
            when: has_gap,
            ..number("gap", "f_ana_turn_gap", Q::Length, [1.0, 1e-3, 1e4])
        },
        // From the mouth of a bore; 0: far inside.
        Setting {
            when: is_bore,
            ..number("length", "f_ana_turn_length", Q::Length, [0.0, 0.0, 1e6])
        },
        AXIS,
        AT_X,
        AT_Y,
        AT_Z,
        OVER_TIME,
        Setting {
            when: |s| is_steady(s) && !is_bore(s),
            ..number(
                "speed",
                "f_ana_turn_speed",
                Q::AngularVelocity,
                [3000.0, -1e6, 1e6],
            )
        },
        // kg/s
        Setting {
            when: |s| is_steady(s) && is_bore(s),
            ..number("flow", "f_ana_turn_flow", Q::Real, [0.01, 0.0, 1e6])
        },
        Setting {
            when: is_steady,
            ..number(
                "around",
                "f_ana_turn_around",
                Q::Temperature,
                [ROOM, 1.0, 5000.0],
            )
        },
        FLUID,
        Setting {
            when: |s| is_air(s) && is_steady(s),
            ..PRESSURE
        },
        DENSITY,
        VISCOSITY,
        CONDUCTIVITY,
        CAPACITY,
        // Of air at rest.
        number(
            "least",
            "f_ana_turn_least",
            Q::HeatTransfer,
            [5.0, 0.0, 1e6],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};
