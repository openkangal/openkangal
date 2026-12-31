// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seebeck Values: bodies in which a current carries heat and warmth drives a
//! current, as the legs of a cooler or a generator (docs/design/heat.md, "Coolers
//! and generators by current").

use super::super::{LoadForm, Symbol};
use super::{number, Q};
use crate::analysis::FacesNeeded;

/// `value + slope t + bend t²` in µV/K with `t` in °C.
pub static SEEBECK_VALUES: LoadForm = LoadForm {
    id: "seebeck_values",
    base: "Seebeck Values",
    command: "ana_seebeck_values",
    faces: FacesNeeded::Some,
    settings: &[
        number("value", "f_ana_seebeck_value", Q::Real, [200.0, -1e4, 1e4]),
        number(
            "slope",
            "f_ana_seebeck_slope",
            Q::Real,
            [0.0, -100.0, 100.0],
        ),
        number("bend", "f_ana_seebeck_bend", Q::Real, [0.0, -10.0, 10.0]),
    ],
    idle_without: &["value", "slope", "bend"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_heat",
};
