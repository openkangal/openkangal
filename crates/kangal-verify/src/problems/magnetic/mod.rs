// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady and alternating currents, and magnets (docs/design/electro.md).

mod ball_magnets;
mod iron_in_a_coil;
mod long_coil;
mod magnet_in_a_bore;
mod rod_in_a_coil;
mod wire_at_high_frequency;
mod wire_pair;

use crate::Problem;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        long_coil::problem(),
        wire_pair::problem(),
        iron_in_a_coil::problem(),
        ball_magnets::problem(),
        magnet_in_a_bore::problem(),
        wire_at_high_frequency::problem(),
        rod_in_a_coil::problem(),
    ]
}
