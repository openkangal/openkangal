// SPDX-License-Identifier: AGPL-3.0-or-later
//! The transmission loss of a chamber between two pipes. With plane waves in
//! all pieces it is `10 lg(1 + (m - 1/m)²/4 sin² kl)`; looked at where the
//! chamber is a quarter of a wave long, where the loss is largest and does
//! not feel the small length the waves near the steps add.

use crate::sound::{run_of, space, with_air, SPEED};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_sound::hand::{chamber, chamber_loss};
use kangal_sound::silencer::Ends;
use kangal_sound::Room;
use std::f64::consts::FRAC_PI_2;

const LENGTH: f64 = 400.0;
const PIPE: f64 = 40.0;
const CHAMBER: f64 = 120.0;

pub fn problem() -> Problem {
    let loss = chamber_loss(CHAMBER / PIPE, LENGTH, FRAC_PI_2 / LENGTH);
    Problem {
        id: "expansion-chamber",
        title: "Transmission loss of an expansion chamber",
        physics: Physics::Sound,
        about: "A chamber three times as wide as the pipes before and behind it, a quarter of a wave long.",
        source: Source::ClosedForm("plane waves in pipes, M. L. Munjal"),
        inputs: with_air(vec![
            Input::new("length of the chamber", LENGTH, "mm"),
            Input::new("height of the pipes", PIPE, "mm"),
            Input::new("height of the chamber", CHAMBER, "mm"),
            Input::new("frequency", 0.25 * SPEED / LENGTH, "Hz"),
        ]),
        checks: vec![
            Check::theory("transmission loss", "dB", loss, 0.02),
            // Nothing is swallowed on the way.
            Check::exact("energy passed and thrown back", "", 1.0, 0.001),
        ],
        status: Status::Solved(Method {
            sizes: &[40.0, 20.0, 13.4],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let along = [-100.0, 0.0, LENGTH, LENGTH + 100.0];
    let mesh = chamber(along, [PIPE, CHAMBER], PIPE, size).to_tet10();
    let space = space(&mesh)?;
    let ends = Ends {
        inlet: space.faces("inlet")?.to_vec(),
        outlet: space.faces("outlet")?.to_vec(),
    };
    let at = [0.25 * SPEED / LENGTH];
    let (found, _) = ends.transmission(&space, Room::default(), &at, &|| false)?;
    let passed = 10f64.powf(-0.1 * found.loss[0]);
    let values = vec![found.loss[0], passed + found.thrown_back[0]];
    Ok(run_of(&mesh, values))
}
