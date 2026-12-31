// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gas in a ring that turns with its walls, one twelfth of it computed. It turns as
//! a solid does; at an even temperature its pressure grows outwards as
//! `exp(w² r² / 2 R T)`, w being the speed of turning.

use crate::gas::{at_rest, run, steady, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_flow::{blocks, Axis, Gas, GasCase, GasCondition, Motion, Place, Wall, WallHeat};
use std::f64::consts::TAU;

/// rad/s
const RATE: f64 = 0.8;
/// Inner and outer radius, m.
const RING: [f64; 2] = [0.5, 1.0];
const PARTS: f64 = 12.0;

pub fn problem() -> Problem {
    Problem {
        id: "turning-drum",
        title: "Gas in a turning drum",
        physics: Physics::Flow,
        about: "A closed ring that turns; one twelfth of it, looked at from the ring.",
        source: Source::ClosedForm("balance of pressure and turning"),
        inputs: vec![
            Input::new("inner radius", 1000.0 * RING[0], "mm"),
            Input::new("outer radius", 1000.0 * RING[1], "mm"),
            Input::new("speed of turning", RATE, "rad/s"),
        ],
        checks: vec![
            Check::exact(
                "logarithm of the pressure over the square of the radius",
                "1/m²",
                0.5 * RATE * RATE,
                0.01,
            ),
            Check::zero("slip against the ring", 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[100.0, 50.0, 25.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let outwards = (500.0 / size).round() as usize;
    let pitch = TAU / PARTS;
    let mut mesh = blocks([outwards, outwards, 2], [false; 3], |p| {
        let radius = RING[0] + (RING[1] - RING[0]) * p.x;
        let out = DVec2::from_angle(pitch * p.y) * radius;
        DVec3::new(out.x, out.y, 0.2 * p.z)
    });
    let sides = (Place::Side(2), Place::Side(3));
    mesh.join_sector(sides, DVec3::ZERO, DVec3::Z, pitch)?;
    let axis = Axis {
        through: DVec3::ZERO,
        rate: DVec3::Z * RATE,
    };
    let gas = Gas {
        viscosity: 0.05,
        ..PLAIN
    };
    let wall = GasCondition::Wall(Wall {
        motion: Motion::Turning(axis),
        heat: WallHeat::Temperature(1.0),
        ..Wall::default()
    });
    let mut case = [0, 1, 4, 5].into_iter().fold(GasCase::new(gas), |c, s| {
        c.with(Place::Side(s), wall.clone())
    });
    case.turning = Some(axis);
    let flow = steady(&mesh, &case, 1e-8, Some(at_rest(&mesh)))?;
    let radius = |i: usize| mesh.centre[i].truncate().length();
    let (inner, outer) = (0, outwards - 1);
    let grows = (flow.pressure[outer] / flow.pressure[inner]).ln()
        / (radius(outer).powi(2) - radius(inner).powi(2));
    let slip = (flow.velocity.iter().zip(&mesh.centre))
        .map(|(u, c)| (*u - axis.velocity(*c)).length())
        .fold(0.0, f64::max);
    Ok(run(&mesh, vec![grows, slip / (RATE * RING[1])]))
}
