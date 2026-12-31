// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round piston that swings in a large rigid wall. The mean pressure on it
//! over `rho c v` is `1 - 2 J1(2ka)/(2ka) + j 2 H1(2ka)/(2ka)`; on the axis the
//! size of the pressure is `2 rho c v |sin(k/2 (sqrt(z² + a²) - z))|`.

use crate::sound::{air, with_air, PA, SPEED};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_sound::c64;
use kangal_sound::radiation::{disc, Around, Radiator, Skin};
use kangal_sound::{hand, piston};
use std::f64::consts::PI;

const RADIUS: f64 = 50.0;
/// Wave number times radius.
const KA: f64 = 2.0;
/// mm/s, the peak.
const VELOCITY: f64 = 1.0;
const FREQUENCY: f64 = KA * SPEED / (2.0 * PI * RADIUS);
/// Before the middle of the piston.
const PLACE: f64 = 40.0;

pub fn problem() -> Problem {
    let z = piston::flanged(KA);
    let whole = PA * air().impedance() * VELOCITY;
    Problem {
        id: "piston-in-wall",
        title: "A round piston in a wall",
        physics: Physics::Sound,
        about: "A round piston swings in a large rigid wall before open air.",
        source: Source::ClosedForm("Rayleigh's integral"),
        inputs: with_air(vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("velocity", VELOCITY, "mm/s"),
            Input::new("frequency", FREQUENCY, "Hz"),
            Input::new("distance of the place", PLACE, "mm"),
        ]),
        checks: vec![
            Check::exact("mean pressure with the velocity", "Pa", whole * z.re, 0.01),
            Check::exact(
                "mean pressure a quarter turn ahead",
                "Pa",
                whole * z.im,
                0.02,
            ),
            Check::exact(
                "pressure on the axis",
                "Pa",
                whole * hand::on_axis(KA / RADIUS, RADIUS, PLACE),
                0.01,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[10.0, 5.0, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let rings = (RADIUS / size).round() as usize;
    let skin = Skin::of(&disc(RADIUS, rings), Around::InWall)?;
    let even = vec![c64::new(VELOCITY, 0.0); skin.pieces.len()];
    let found = Radiator::of(&skin, air(), even, FREQUENCY, &|| false)?;
    let (mut sum, mut area) = (c64::default(), 0.0);
    for (p, piece) in found.pressure.iter().zip(&skin.pieces) {
        sum += *p * piece.area;
        area += piece.area;
    }
    let mean = sum * (PA / area);
    Ok(Run {
        elements: skin.pieces.len(),
        nodes: 0,
        values: vec![
            mean.re,
            mean.im,
            PA * found.at(&[[0.0, 0.0, PLACE]])[0].norm(),
        ],
    })
}
