// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spray Nozzle: the grains or drops of a flow come out of the middle of a small face, not
//! with the fluid (docs/design/flow-sprays.md). It belongs to the flows, which have code of
//! their own.

use super::stream_rows::{choice, number};
use super::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

fn is_flat(s: &Settings) -> bool {
    s.chosen("shape") == "flat"
}

/// Degrees to what an angle is kept in.
const DEGREE: f64 = std::f64::consts::PI / 180.0;

pub static SPRAY_NOZZLE: LoadForm = LoadForm {
    id: "spray_nozzle",
    base: "Spray Nozzle",
    command: "ana_spray_nozzle",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "shape",
            "f_ana_nozzle_shape",
            &["full", "hollow", "flat"],
            &["ana_nozzle_full", "ana_nozzle_hollow", "ana_nozzle_flat"],
            0,
        ),
        number(
            "opening",
            "f_ana_nozzle_opening",
            Q::Angle,
            [60.0 * DEGREE, 0.0, 170.0 * DEGREE],
        ),
        Setting {
            when: is_flat,
            ..number(
                "turned",
                "f_ana_nozzle_turned",
                Q::Angle,
                [0.0, -180.0 * DEGREE, 180.0 * DEGREE],
            )
        },
        // mm.
        number("hole", "f_ana_nozzle_hole", Q::Length, [1.0, 0.0, 1000.0]),
        // m/s, kg/s.
        number("speed", "f_ana_nozzle_speed", Q::Real, [20.0, 0.0, 2000.0]),
        number("rate", "f_ana_nozzle_rate", Q::Real, [0.01, 1e-9, 1e4]),
        // K.
        number(
            "temperature",
            "f_ana_nozzle_degrees",
            Q::Temperature,
            [293.15, 1.0, 3000.0],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_flow",
};
