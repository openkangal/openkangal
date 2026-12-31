// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow warmed through a plate: heat conducted in the plate and carried by
//! the fluid, computed together.
//!
//! Far behind the inlet the temperatures keep their shape and only come nearer
//! to that outside the plate. With `s` across the channel (height `H`) and
//! `B = ks H / (t kf)` for the plate (thickness `t`) the shape follows from
//! `T'' + L 6 s (1 - s) T = 0`, `T'(0) = B T(0)`, `T'(1) = 0`: the problem of
//! Graetz behind a resistance (Shah and London 1978). Worked out by steps along
//! `s`: for `B` = 14/3 `L` = 1.63657, the wall has 0.35069 of the difference of the
//! fluid, and the heat number over `2 H` is 5.0410. (For a wall without
//! resistance the same steps give 4.861, the number of the tables.) Conduction
//! along the channel, left out here, is a thousandth.

use crate::flow::{boxed, fluid, outlet, profile, run, steady, still, warm};
use crate::flow::{HIGH_X, HIGH_Y, LOW_X, LOW_Y};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Block, Case, Fineness, Flow, Heat, Mesh, Place, Solid};

const THICK: f64 = 0.3;
const HIGH: f64 = 0.7;
const FLUID: f64 = 0.02;
const PLATE: f64 = 0.04;
const LONG: f64 = 12.0;
/// The temperature outside the plate; the fluid enters with zero.
const OUTSIDE: f64 = 1.0;

pub fn problem() -> Problem {
    Problem {
        id: "channel-behind-plate",
        title: "Flow warmed through a plate",
        physics: Physics::Flow,
        about: "A channel between an insulated wall and a plate that is warm outside, mean speed 1 m/s; far behind the inlet: the heat number, the temperature of the wall, and how fast the fluid warms.",
        source: Source::ClosedForm("Graetz's problem behind a resistance"),
        inputs: vec![
            Input::new("thickness of the plate", 1000.0 * THICK, "mm"),
            Input::new("height of the channel", 1000.0 * HIGH, "mm"),
            Input::new("conductivity of the plate", PLATE, "W/(m K)"),
            Input::new("conductivity of the fluid", FLUID, "W/(m K)"),
        ],
        checks: vec![
            Check::exact("heat number", "", 5.0410, 0.02),
            Check::exact("wall over fluid", "", 0.350_69, 0.02),
            Check::exact("approach", "1/m", 1.636_57 * FLUID / (HIGH * HIGH), 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5],
            judged_from: 1,
            solve,
        }),
    }
}

/// The face of the plate does not lie on a line of the cells.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let far = 1e3;
    let plate = Block {
        low: DVec3::splat(-far),
        high: DVec3::new(far, THICK, far),
        face: 1,
    };
    let fine = Fineness {
        solid: true,
        ..Fineness::even(h)
    };
    let room = (DVec3::ZERO, DVec3::new(LONG, 1.0, h));
    let mesh = boxed(&plate, room, [false, false, true], &fine)?;
    let enters = |p: DVec3| {
        let s = ((p.y - THICK) / HIGH).clamp(0.0, 1.0);
        DVec3::X * (6.0 * s * (1.0 - s))
    };
    let mut case = Case::new(fluid(FLUID, 1.0))
        .with(LOW_X, profile(enters))
        .with(HIGH_X, outlet())
        .with(LOW_Y, warm(OUTSIDE))
        .with(HIGH_Y, still());
    case.heat = Heat::Carried;
    case.solid = Some(Solid {
        density: 1.0,
        conductivity: PLATE,
        heat_capacity: 1.0,
        source: 0.0,
    });
    let flow = steady(&mesh, &case)?;
    let (first, last) = (LONG * 0.625 + 0.5 * h, LONG * 0.875 + 0.5 * h);
    let (early, late) = (
        carried(&mesh, &flow, first, h),
        carried(&mesh, &flow, last, h),
    );
    let wall = (flow.walls.iter())
        .find(|w| matches!(w.place, Place::Wall(_)) && (w.centre.x - last).abs() < 0.1 * h)
        .ok_or(VerifyError::NothingToMeasure("the plate"))?;
    let film = wall.heat / (wall.temperature - late);
    let values = vec![
        film * 2.0 * HIGH / FLUID,
        (OUTSIDE - wall.temperature) / (OUTSIDE - late),
        ((OUTSIDE - early) / (OUTSIDE - late)).ln() / (last - first),
    ];
    Ok(run(&mesh, values))
}

/// The mean temperature of what flows through the column of cells at `x`.
fn carried(mesh: &Mesh, flow: &Flow, x: f64, h: f64) -> f64 {
    let (passes, heat) = (0..mesh.fluid)
        .filter(|c| (mesh.centre[*c].x - x).abs() < 0.1 * h)
        .map(|c| (flow.velocity[c].x * mesh.volume[c], flow.temperature[c]))
        .fold((0.0, 0.0), |(p, q), (u, t)| (p + u, q + u * t));
    heat / passes
}
