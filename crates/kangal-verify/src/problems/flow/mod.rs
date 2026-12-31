// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and the heat it carries (docs/design/flow-core.md).

mod backward_step;
mod channel_behind_plate;
mod cooled_plate;
mod cylinder_shedding;
mod cylinder_steady;
mod decaying_eddies;
mod flame_in_a_chamber;
mod flat_plate;
mod lid_cavity;
mod pipe_laminar;
mod pipe_turbulent;
mod plate_turns;
mod sharp_tee;
mod shining_walls;
mod turbulent_plate;
mod turbulent_step;
mod turning_shaft;
mod warm_cavity;
mod warm_channel;

use crate::Problem;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        pipe_laminar::problem(),
        turning_shaft::problem(),
        lid_cavity::problem(),
        backward_step::problem(),
        flat_plate::problem(),
        flat_plate::layered(),
        cylinder_steady::problem(),
        cylinder_shedding::problem(),
        cylinder_shedding::found_steps(),
        decaying_eddies::problem(),
        pipe_turbulent::smooth(),
        pipe_turbulent::rough(),
        turbulent_step::problem(),
        turbulent_plate::problem(),
        plate_turns::by_stream(),
        plate_turns::in_place(),
        sharp_tee::problem(),
        warm_channel::problem(),
        warm_cavity::problem(),
        cooled_plate::problem(),
        channel_behind_plate::problem(),
        flame_in_a_chamber::problem(),
        shining_walls::clear(),
        shining_walls::smoke(),
    ]
}
