// SPDX-License-Identifier: AGPL-3.0-or-later
//! Charges at rest (docs/design/electro.md).

mod charged_ball;
mod coaxial_line;
mod disc_capacitor;
mod plate_that_pulls;
mod sphere_in_a_field;

use crate::Problem;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        coaxial_line::problem(),
        sphere_in_a_field::problem(),
        disc_capacitor::problem(),
        charged_ball::problem(),
        plate_that_pulls::problem(),
    ]
}
