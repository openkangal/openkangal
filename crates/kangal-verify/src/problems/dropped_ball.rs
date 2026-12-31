// SPDX-License-Identifier: AGPL-3.0-or-later
//! An elastic ball falls on a rigid floor. As long as it hits slowly against
//! the speed of sound in it, the floor feels the force of a contact at rest
//! (Hertz 1882): `F = k x^1.5` with `k = 4/3 E / (1 - nu²) sqrt(R)`, the
//! largest approach `x = (5/4 m v² / k)^0.4`, together for `2.943 x / v`.
//! Johnson, Contact Mechanics (1985), 11.4. A quarter of the ball is computed.

use super::with_steel;
use crate::engine::{DENSITY, POISSON, YOUNG};
use crate::impact::{balance, follow, measured, quarter_ball};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_fe::nonlinear::Law;
use kangal_impact::{hand, Body, Drop, DropReport};

const RADIUS: f64 = 10.0;
/// mm; high enough that the flat reaches over some elements.
const HEIGHT: f64 = 50_000.0;

fn fall() -> Drop {
    Drop::from(HEIGHT, [0.0, 0.0, -1.0])
}

pub fn problem() -> Problem {
    let mass = hand::ball_mass(RADIUS, DENSITY);
    let [force, _, time] = hand::ball_on_floor([RADIUS, mass], [YOUNG, POISSON], fall().speed());
    Problem {
        id: "dropped-ball",
        title: "Dropped ball",
        physics: Physics::Impact,
        about: "An elastic ball falls on a rigid floor and jumps back.",
        source: Source::ClosedForm("Hertz; Johnson, Contact Mechanics, 11.4"),
        inputs: with_steel(vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::theory("largest force", "N", force, 0.05),
            Check::theory("time of contact", "s", time, 0.05),
            Check::theory("energy found over that brought in", "", 1.0, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[1.25, 0.833, 0.625],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let law = Law::Elastic {
        young: YOUNG,
        poisson: POISSON,
    };
    let mesh = quarter_ball(RADIUS, (RADIUS / size).round() as usize).to_tet10();
    let ball = Body::new("Ball", mesh, law, DENSITY);
    let mut study = (fall().study(vec![ball])).map_err(|e| VerifyError::Engine(e.to_string()))?;
    study.settings.frames = 0;
    study.hold_set(0, "x0", [true, false, false]);
    study.hold_set(0, "y0", [false, true, false]);
    let out = follow(&study)?;
    let report = DropReport::of(&out);
    let [first, last] = report.contact.unwrap_or([0.0; 2]);
    Ok(measured(
        &study,
        vec![4.0 * report.force, last - first, balance(&out)],
    ))
}
