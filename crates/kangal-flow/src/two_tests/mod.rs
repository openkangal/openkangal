// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two fluids in one room against closed forms and measurements.

mod columns;
mod cushions;
mod drops;
mod levels;
mod still;
mod swings;
mod vapour;

use crate::two::{solve_two, End, Filled, Matter, Pulls, Runs, TwoFlow, TwoFluids};
use crate::{blocks, build, Fineness, Joined, Mesh, NoWalls, Place, Room, Walls};
use glam::DVec3;

const G: f64 = 9.81;

/// Water under air in a box or a vessel that slides along its walls.
fn water(start: Vec<Filled>) -> TwoFluids {
    TwoFluids {
        liquid: Matter::WATER,
        gas: Matter::AIR,
        pulls: Pulls {
            weight: DVec3::NEG_Z * G,
            moved: None,
        },
        tension: None,
        ends: Vec::new(),
        sticks: false,
        start,
        cushion: None,
    }
}

fn below(z: f64) -> Filled {
    Filled::Below {
        through: DVec3::Z * z,
        up: DVec3::Z,
    }
}

/// A box of even cells from zero on.
fn box_of(count: [usize; 3], size: DVec3) -> Mesh {
    blocks(count, [false; 3], |p| p * size)
}

fn run(mesh: &Mesh, case: &TwoFluids, runs: Runs) -> TwoFlow {
    solve_two(mesh, case, &runs, &|| false, &mut |_| ()).unwrap()
}
