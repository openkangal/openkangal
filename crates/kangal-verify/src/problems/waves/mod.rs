// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electromagnetic waves and lines (docs/design/waves.md).

mod coaxial_line;
mod round_cavity;

use crate::Problem;

/// Ohm: of empty space.
const Z_0: f64 = 376.730_313_668;
/// mm/s.
const LIGHT: f64 = 2.997_924_58e11;
/// Ohm mm, about that of copper.
const COPPER: f64 = 1.72e-5;

pub(super) fn problems() -> Vec<Problem> {
    vec![round_cavity::problem(), coaxial_line::problem()]
}
