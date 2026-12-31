// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases up to and beyond the speed of sound (docs/design/flow-gas.md).

mod blunt_body;
mod burnt_nozzle;
mod dense_nozzle;
mod kerosene_flame;
mod nozzle;
mod shock_tube;
mod sliding_wall;
mod turbulent_plate;
mod turning_drum;
mod wedge;

use crate::Problem;

pub(super) fn problems() -> Vec<Problem> {
    vec![
        nozzle::free(),
        nozzle::shocked(),
        burnt_nozzle::problem(),
        dense_nozzle::problem(),
        kerosene_flame::problem(),
        shock_tube::problem(),
        wedge::problem(),
        blunt_body::problem(),
        sliding_wall::problem(),
        turning_drum::problem(),
        turbulent_plate::problem(),
    ]
}
