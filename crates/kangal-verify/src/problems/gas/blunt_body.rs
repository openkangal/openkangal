// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round bar across a stream of twice the speed of sound. The shock stands off
//! before it, and square to the stream on the middle line; from there the gas comes
//! to rest without loss (Rayleigh's formula). The cells are cut at the bar.

use crate::flow::{boxed, HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::gas::{against, run, steady, K, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::gas::hand;
use kangal_flow::{Fineness, GasCase, GasCondition, GasEntering, Place, Rod};

const MACH: f64 = 2.0;

pub fn problem() -> Problem {
    let behind = hand::shock(K, MACH).map_or(f64::NAN, |s| s.rest_pressure);
    let rest = behind * hand::rest_pressure(K, MACH);
    Problem {
        id: "blunt-body",
        title: "Round bar in a fast stream",
        physics: Physics::Flow,
        about: "A bar of 1 m across a stream of twice the speed of sound.",
        source: Source::ClosedForm("Rayleigh, NACA Report 1135"),
        inputs: vec![
            Input::new("speed over that of sound", MACH, ""),
            Input::new("thickness of the bar", 1000.0, "mm"),
        ],
        checks: vec![Check::exact(
            "largest pressure on the bar over that before",
            "",
            rest,
            0.02,
        )],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5, 31.25],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let bar = Rod {
        through: DVec3::new(0.0, 0.013, 0.0),
        along: DVec3::Z,
        radius: 0.5,
        face: 1,
    };
    let fine = Fineness {
        at_walls: 1,
        keep: [false, false, true],
        ..Fineness::even(h)
    };
    let (low, high) = (DVec3::new(-2.0, -2.5, 0.0), DVec3::new(0.375, 2.5, h));
    let mesh = boxed(&bar, (low, high), [false; 3], &fine)?;
    let stream = GasCondition::Stream(DVec3::X * MACH * K.sqrt(), 1.0, GasEntering::at(1.0));
    let case = GasCase::new(PLAIN)
        .with(LOW_X, stream.clone())
        .with(LOW_Y, stream.clone())
        .with(HIGH_Y, stream)
        .with(HIGH_X, against(1.0));
    let flow = steady(&mesh, &case, 1e-4, None)?;
    let largest = (flow.walls.iter())
        .filter(|w| w.place == Place::Wall(1))
        .map(|w| w.pressure)
        .fold(0.0, f64::max);
    Ok(run(&mesh, vec![largest]))
}
