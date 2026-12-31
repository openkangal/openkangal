// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plane wave in a pipe whose far end swallows half of its energy. The echo
//! has `sqrt(1/2)` of the pressure, so at `x` the size of the pressure is
//! `|e^(-jkx) + sqrt(1/2) e^(-jk(2l - x))|`.

use crate::engine::{mesh, set};
use crate::geometry::{rectangle, Part};
use crate::sound::{air, run_of, space, with_air, PA, SPEED};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_sound::c64;
use kangal_sound::{Border, Moving, Room, Wall};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

const LENGTH: f64 = 800.0;
const SIDE: f64 = 50.0;
const FREQUENCY: f64 = 1000.0;
/// Where the pressure is read, from the entry.
const PLACE: f64 = 200.0;
/// Of the wave that comes in, Pa.
const PRESSURE: f64 = 1.0;

pub fn problem() -> Problem {
    let k = TAU * FREQUENCY / SPEED;
    let wave = |way: f64, size: f64| c64::from_polar(size, -k * way);
    let there = wave(PLACE, 1.0) + wave(2.0 * LENGTH - PLACE, FRAC_1_SQRT_2);
    // Half of p²/(2 rho c) times the area; mW.
    let p = PRESSURE / PA;
    let taken = 0.5 * p * p / (2.0 * air().impedance()) * SIDE * SIDE;
    Problem {
        id: "echo-in-pipe",
        title: "A plane wave and its echo in a pipe",
        physics: Physics::Sound,
        about: "A wave runs through a square pipe whose far end swallows half of its energy.",
        source: Source::ClosedForm("plane waves"),
        inputs: with_air(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side", SIDE, "mm"),
            Input::new("frequency", FREQUENCY, "Hz"),
            Input::new("pressure of the wave", PRESSURE, "Pa"),
            Input::new("place", PLACE, "mm"),
        ]),
        checks: vec![
            Check::exact("pressure at the place", "Pa", PRESSURE * there.norm(), 0.01),
            Check::exact("power the end swallows", "mW", taken, 0.005),
        ],
        status: Status::Solved(Method {
            sizes: &[70.0, 50.0, 30.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(SIDE, SIDE), LENGTH)?;
    let mesh = mesh(&part, size)?;
    let space = space(&mesh)?;
    let faces = |of| space.faces(&set(of)).map(<[_]>::to_vec);
    let room = Room {
        borders: vec![Border {
            faces: faces(part.end()?)?,
            wall: Wall::Share(0.5),
        }],
        sources: vec![kangal_sound::Source::steady(Moving::Wave {
            faces: faces(part.start()?)?,
            pressure: c64::new(PRESSURE / PA, 0.0),
        })],
        ..Room::default()
    };
    let sound = room.solve(&space, &[FREQUENCY], &|| false)?;
    let place = space.at([0.4 * SIDE, 0.3 * SIDE, PLACE])?;
    let values = vec![PA * sound.read(&place)[0].norm(), sound.taken(0)[0]];
    Ok(run_of(&mesh, values))
}
