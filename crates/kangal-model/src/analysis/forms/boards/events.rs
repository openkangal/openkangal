// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens to a board in a year, one load for each kind of event
//! (docs/design/boards.md, "A life of events").

use super::{choice, number, ZERO};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

fn in_chamber(s: &Settings) -> bool {
    s.chosen("is") == "chamber"
}

/// Cycles of temperature that come so often a year.
pub static BOARD_EVENT: LoadForm = LoadForm {
    id: "board_event",
    base: "Board Event",
    command: "ana_board_event",
    faces: FacesNeeded::None,
    settings: &[
        choice(
            "is",
            "f_ana_board_event_is",
            &["power", "chamber"],
            &["ana_board_on_and_off", "ana_board_chamber"],
        ),
        number("times", "f_ana_board_times", Q::Real, [365.0, 1e-6, 1e9]),
        Setting {
            when: in_chamber,
            ..number(
                "low",
                "f_ana_board_low",
                Q::Temperature,
                [ZERO - 20.0, 50.0, 1500.0],
            )
        },
        Setting {
            when: in_chamber,
            ..number(
                "high",
                "f_ana_board_high",
                Q::Temperature,
                [ZERO + 60.0, 50.0, 1500.0],
            )
        },
        // Minutes.
        number("dwell", "f_ana_board_dwell", Q::Real, [480.0, 0.01, 1e7]),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_board_case",
};
