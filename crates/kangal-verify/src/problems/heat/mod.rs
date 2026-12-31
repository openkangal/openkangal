// SPDX-License-Identifier: AGPL-3.0-or-later
//! Radiation, melting, moving heat, currents, and heat taken by a flow
//! (docs/design/heat.md).

mod freezing_melt;
mod plate_over_channel;
mod running_spot;
mod shield_between_plates;
mod tubes_that_radiate;
mod wire_with_current;

use crate::Problem;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        tubes_that_radiate::problem(),
        shield_between_plates::problem(),
        freezing_melt::problem(),
        running_spot::problem(),
        wire_with_current::problem(),
        plate_over_channel::problem(),
    ]
}
