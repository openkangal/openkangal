// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sea Waves: even waves that pass the round bars of a Frame study
//! (docs/design/frame-case.md, "Sea Waves").

use super::stream_rows::{choice, number};
use super::{FacesNeeded, LoadForm, Setting, Symbol};
use crate::units::Quantity as Q;

/// The farthest place, mm.
const FAR: f64 = 1e7;

pub static SEA_WAVES: LoadForm = LoadForm {
    id: "sea_waves",
    base: "Sea Waves",
    command: "ana_sea_waves",
    faces: FacesNeeded::None,
    settings: &[
        number("height", "f_ana_sea_height", Q::Length, [2000.0, 1e-2, 1e5]),
        number("period", "f_ana_sea_period", Q::Time, [8.0, 1e-2, 1e3]),
        number("deep", "f_ana_sea_deep", Q::Length, [20_000.0, 1.0, FAR]),
        choice(
            "up",
            "f_ana_sea_up",
            &["z", "y", "x"],
            &["ana_toward_z", "ana_toward_y", "ana_toward_x"],
            0,
        ),
        number("level", "f_ana_sea_level", Q::Length, [0.0, -FAR, FAR]),
        number("toward", "f_ana_sea_toward", Q::Angle, [0.0, -6.3, 6.3]),
        choice(
            "crest",
            "f_ana_sea_crest",
            &["push", "tip", "typed"],
            &["ana_sea_push", "ana_sea_tip", "ana_sea_typed"],
            0,
        ),
        Setting {
            when: |s| s.chosen("crest") == "typed",
            ..number(
                "crest_at",
                "f_ana_sea_crest_at",
                Q::Length,
                [0.0, -FAR, FAR],
            )
        },
        number("drag", "f_ana_sea_drag", Q::Real, [1.05, 0.0, 10.0]),
        number("inertia", "f_ana_sea_inertia", Q::Real, [2.0, 0.0, 10.0]),
        // kg/m³
        number(
            "density",
            "f_ana_fluid_density",
            Q::Real,
            [1025.0, 1.0, 3e4],
        ),
    ],
    idle_without: &["height"],
    symbol: Symbol::None,
    no_study: "err_ana_no_frame_case",
};
