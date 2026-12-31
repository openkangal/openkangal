// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where waves come in and go out in a study of waves: its ports.

use super::super::{LoadForm, Setting, Symbol};
use super::{always, choice, count, number, Q};
use crate::analysis::FacesNeeded;

/// When all ports of a study are driven together: a part of its power, and by
/// how much the wave runs ahead.
const SHARE: Setting = number("share", "f_ana_wave_port_share", Q::Real, [1.0, 0.0, 1e6]);
const AHEAD: Setting = number(
    "ahead",
    "f_ana_wave_port_ahead",
    Q::Angle,
    [0.0, -2.0 * std::f64::consts::PI, 2.0 * std::f64::consts::PI],
);

/// Ports with the same number are one pair; 0: none.
const PAIR: Setting = count("pair", "f_ana_wave_port_pair", [0, 0, 50], always);

/// The end of a guide or a line.
pub static WAVE_PORT: LoadForm = LoadForm {
    id: "wave_port",
    base: "Wave Port",
    command: "ana_wave_port",
    faces: FacesNeeded::Some,
    settings: &[
        count("modes", "f_ana_wave_port_modes", [1, 1, 20], always),
        choice(
            "refer",
            "f_ana_wave_port_refer",
            &["own", "given"],
            &["ana_wave_refer_own", "ana_wave_refer_given"],
        ),
        Setting {
            when: |s| s.chosen("refer") == "given",
            ..number(
                "resistance",
                "f_ana_wave_port_resistance",
                Q::Resistance,
                [50.0, 0.001, 1e6],
            )
        },
        // Into the bodies.
        number(
            "moved",
            "f_ana_wave_port_moved",
            Q::Length,
            [0.0, -1e6, 1e6],
        ),
        PAIR,
        SHARE,
        AHEAD,
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_wave_ports_case",
};

/// A source between two conductors.
pub static WAVE_GAP: LoadForm = LoadForm {
    id: "wave_gap",
    base: "Gap Port",
    command: "ana_wave_gap",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "resistance",
            "f_ana_wave_port_resistance",
            Q::Resistance,
            [50.0, 0.001, 1e6],
        ),
        PAIR,
        SHARE,
        AHEAD,
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_wave_ports_case",
};
