// SPDX-License-Identifier: AGPL-3.0-or-later
//! A ball in open air whose skin moves in and out evenly:
//! `p = rho c v j ka / (1 + j ka)` on the skin. At `ka = pi`, where the space
//! inside rings and an equation for the outside alone would fail.

use crate::sound::{air, with_air, PA, SPEED};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_sound::c64;
use kangal_sound::hand;
use kangal_sound::radiation::{ball, Around, Radiator, Skin};
use std::f64::consts::PI;

const RADIUS: f64 = 100.0;
/// mm/s, the peak.
const VELOCITY: f64 = 1.0;
const FREQUENCY: f64 = 0.5 * SPEED / RADIUS;
/// From the middle of the ball.
const PLACE: f64 = 1000.0;

pub fn problem() -> Problem {
    let z = hand::breathing_ball(PI);
    let on_skin = air().impedance() * VELOCITY * z.norm();
    let power = 0.5 * air().impedance() * VELOCITY * VELOCITY * z.re * 4.0 * PI * RADIUS * RADIUS;
    Problem {
        id: "breathing-ball",
        title: "Sound of a ball that breathes",
        physics: Physics::Sound,
        about: "A ball in open air whose skin moves in and out evenly.",
        source: Source::ClosedForm("spherical waves"),
        inputs: with_air(vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("velocity", VELOCITY, "mm/s"),
            Input::new("frequency", FREQUENCY, "Hz"),
            Input::new("distance of the place", PLACE, "mm"),
        ]),
        checks: vec![
            Check::exact("pressure on the skin", "Pa", PA * on_skin, 0.03),
            Check::exact(
                "pressure at the place",
                "Pa",
                PA * on_skin * RADIUS / PLACE,
                0.03,
            ),
            Check::exact("sound power", "mW", power, 0.04),
        ],
        status: Status::Solved(Method {
            sizes: &[60.0, 30.0, 15.0],
            judged_from: 2,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // The edges of the icosahedron are a little longer than the radius and
    // halve each time.
    let times = (1.05 * RADIUS / size).log2().ceil().max(0.0) as usize;
    let skin = Skin::of(&ball([0.0; 3], RADIUS, times), Around::Free)?;
    let even = vec![c64::new(VELOCITY, 0.0); skin.pieces.len()];
    let found = Radiator::of(&skin, air(), even, FREQUENCY, &|| false)?;
    let sum: f64 = found.pressure.iter().map(|p| p.norm()).sum();
    let place = found.at(&[[0.0, 0.6 * PLACE, 0.8 * PLACE]])[0];
    Ok(Run {
        elements: skin.pieces.len(),
        nodes: 0,
        values: vec![
            PA * sum / skin.pieces.len() as f64,
            PA * place.norm(),
            found.power(),
        ],
    })
}
