// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas between a wall at rest that lets no heat through and one that slides as fast
//! as sound. The pull is the same all through the gap, and its work leaves as heat
//! through the wall that slides: with an even viscosity `mu`, a gap `h` and a
//! speed `u` the pull is `mu u / h`, the heat `mu u² / h`, and the gas at the still
//! wall is warmer by `Pr u² / 2 cp` (Couette's flow with friction heat, as in
//! Schlichting, *Boundary-Layer Theory*).

use crate::flow::{HIGH_Y, LOW_Y};
use crate::gas::{at_rest, run, steady, K, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{blocks, Gas, GasCase, GasCondition, Motion, Wall, WallHeat};

const VISCOSITY: f64 = 0.01;

pub fn problem() -> Problem {
    let pull = VISCOSITY * K.sqrt();
    let warmer = PLAIN.prandtl * K / (2.0 * PLAIN.heat_capacity);
    Problem {
        id: "sliding-wall-heat",
        title: "Friction heat in a gap",
        physics: Physics::Flow,
        about: "Gas in a gap of 1 m whose upper wall slides with the speed of sound.",
        source: Source::ClosedForm("Couette's flow with friction heat"),
        inputs: vec![
            Input::new("gap", 1000.0, "mm"),
            Input::new("viscosity", VISCOSITY, "Pa s"),
            Input::new("Prandtl number", PLAIN.prandtl, ""),
        ],
        checks: vec![
            Check::exact("pull on the still wall", "Pa", pull, 0.01),
            Check::exact("temperature of the still wall", "K", 1.0 + warmer, 0.01),
            Check::exact(
                "heat out of the sliding wall",
                "W/m²",
                pull * K.sqrt(),
                0.01,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5, 31.25],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let across = (1000.0 / size).round() as usize;
    let mesh = blocks([1, across, 1], [true, false, true], |p| {
        p * DVec3::new(0.1, 1.0, 0.1)
    });
    let slides = Wall {
        motion: Motion::Sliding(DVec3::X * K.sqrt()),
        heat: WallHeat::Temperature(1.0),
        ..Wall::default()
    };
    let gas = Gas {
        viscosity: VISCOSITY,
        ..PLAIN
    };
    let case = GasCase::new(gas)
        .with(LOW_Y, GasCondition::Wall(Wall::default()))
        .with(HIGH_Y, GasCondition::Wall(slides));
    let flow = steady(&mesh, &case, 1e-9, Some(at_rest(&mesh)))?;
    let of = |place| (flow.walls.iter()).find(|w| w.place == place);
    let (Some(still), Some(top)) = (of(LOW_Y), of(HIGH_Y)) else {
        return Err(VerifyError::NothingToMeasure("the walls"));
    };
    Ok(run(
        &mesh,
        vec![still.shear.x, still.temperature, -top.heat],
    ))
}
