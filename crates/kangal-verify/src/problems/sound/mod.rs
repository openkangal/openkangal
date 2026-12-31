// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound in closed and open spaces (docs/design/sound.md).

mod box_resonances;
mod breathing_ball;
mod echo_in_pipe;
mod expansion_chamber;
mod piston_in_wall;
mod plate_with_water;
mod round_pipe;

use crate::Problem;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        box_resonances::problem(),
        round_pipe::problem(),
        echo_in_pipe::problem(),
        expansion_chamber::problem(),
        breathing_ball::problem(),
        piston_in_wall::problem(),
        plate_with_water::problem(),
    ]
}
