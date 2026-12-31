// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stream of twice the speed of sound along a floor that rises by 10 degrees.
//! The shock from the edge turns all of it at once, so that everything behind it
//! has one pressure.

use crate::flow::{HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::gas::{against, run, steady, K, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::gas::hand;
use kangal_flow::{blocks, GasCase, GasCondition, GasEntering, Wall};

const MACH: f64 = 2.0;
const TURN: f64 = 10.0;

pub fn problem() -> Problem {
    let turn = TURN.to_radians();
    let angle = hand::shock_angle(K, MACH, turn).unwrap_or(f64::NAN);
    let across = hand::shock(K, MACH * angle.sin());
    let pressure = across.map_or(f64::NAN, |s| s.pressure);
    let mach = across.map_or(f64::NAN, |s| s.mach / (angle - turn).sin());
    Problem {
        id: "wedge-shock",
        title: "Shock at an edge",
        physics: Physics::Flow,
        about: "A stream of twice the speed of sound along a floor that rises by 10 degrees.",
        source: Source::ClosedForm("slanted shock, NACA Report 1135"),
        inputs: vec![
            Input::new("speed over that of sound", MACH, ""),
            Input::new("rise of the floor", TURN, "deg"),
        ],
        checks: vec![
            Check::exact("pressure on the slope over that before", "", pressure, 0.01),
            Check::exact("speed over that of sound on the slope", "", mach, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[40.0, 20.0, 10.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    const BEFORE: f64 = 0.4;
    let along = (1400.0 / size).round() as usize;
    let up = (1000.0 / size).round() as usize;
    let mesh = blocks([along, up, 1], [false; 3], |p| {
        let x = 1.4 * p.x - BEFORE;
        let floor = x.max(0.0) * TURN.to_radians().tan();
        DVec3::new(x, floor + (1.0 - floor) * p.y, 0.1 * p.z)
    });
    let stream = GasCondition::Stream(DVec3::X * MACH * K.sqrt(), 1.0, GasEntering::at(1.0));
    let case = GasCase::new(PLAIN)
        .with(LOW_X, stream.clone())
        .with(HIGH_Y, stream)
        .with(HIGH_X, against(1.0))
        .with(LOW_Y, GasCondition::Wall(Wall::default()));
    let flow = steady(&mesh, &case, 1e-5, None)?;
    // Away from the edge, where a shock is a few cells thick.
    let (mut pressure, mut mach, mut count) = (0.0, 0.0, 0.0);
    for w in flow.walls.iter().filter(|w| w.place == LOW_Y) {
        if (0.4..0.9).contains(&w.centre.x) {
            pressure += w.pressure;
            mach += flow.mach(&PLAIN, w.cell as usize);
            count += 1.0;
        }
    }
    Ok(run(&mesh, vec![pressure / count, mach / count]))
}
