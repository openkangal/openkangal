// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases that Enter: how moist the air is that comes in through the faces of an inlet, an
//! opening or a blowing wall, and what other gases it brings (docs/design/air-of-rooms.md).
//! It belongs to the flows, which have code of their own.

use super::stream_rows::number;
use super::{LoadForm, Setting, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// Percent of the mass.
const fn part(id: &'static str, key: &'static str) -> Setting {
    number(id, key, Q::Real, [0.0, 0.0, 100.0])
}

pub static GASES_IN: LoadForm = LoadForm {
    id: "gases_in",
    base: "Gases that Enter",
    command: "ana_gases_in",
    faces: FacesNeeded::Some,
    settings: &[
        // Relative, percent; at the temperature of what enters.
        number(
            "humidity",
            "f_ana_gases_humidity",
            Q::Real,
            [50.0, 0.0, 100.0],
        ),
        part("first", "f_ana_gases_first"),
        part("second", "f_ana_gases_second"),
        part("third", "f_ana_gases_third"),
    ],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_flow",
};
