// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heater against Ice: faces in a stream with a cloud that are warmed from inside
//! (docs/design/flow-ice.md). It belongs to the flows, which have code of their own.

use super::stream_rows::{choice, number};
use super::{LoadForm, Setting, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

pub static ICE_HEATER: LoadForm = LoadForm {
    id: "ice_heater",
    base: "Heater against Ice",
    command: "ana_ice_heater",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "gives",
            "f_ana_ice_gives",
            &["keeps", "flux"],
            &["ana_ice_keeps", "ana_ice_flux"],
            0,
        ),
        // K: above freezing, and where the law of the vapour holds.
        Setting {
            when: |s| s.chosen("gives") == "keeps",
            ..number(
                "temperature",
                "f_ana_ice_kept_at",
                Q::Temperature,
                [275.15, 273.25, 323.15],
            )
        },
        // W/m².
        Setting {
            when: |s| s.chosen("gives") == "flux",
            ..number("flux", "f_ana_ice_heat", Q::Real, [5000.0, 0.0, 1e7])
        },
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_flow",
};
