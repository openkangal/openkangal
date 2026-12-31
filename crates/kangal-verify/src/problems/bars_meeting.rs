// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar hits an equal one at rest. Both waves need `2 L / c` to come back
//! from the free ends; then the bars part and have exchanged their speeds.
//! Their meshes do not fit each other.

use super::with_steel;
use crate::engine::{DENSITY, YOUNG};
use crate::impact::{balance, bar, follow, measured, passes};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_fe::nonlinear::Law;
use kangal_impact::{hand, Body, Settings, Study};

const LENGTH: f64 = 40.0;
const SIDE: f64 = 6.0;
/// mm/s.
const SPEED: f64 = 2000.0;

pub fn problem() -> Problem {
    let together = hand::bar_contact_time(YOUNG, DENSITY, LENGTH);
    Problem {
        id: "bars-meeting",
        title: "Two bars meet",
        physics: Physics::Impact,
        about: "A bar hits an equal one at rest and gives it its speed.",
        source: Source::ClosedForm("waves along slender bars"),
        inputs: with_steel(vec![
            Input::new("length of each", LENGTH, "mm"),
            Input::new("speed of the first", SPEED, "mm/s"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::exact("speed of the second after it", "mm/s", SPEED, 0.03),
            Check::exact("half the time of contact", "s", 0.5 * together, 0.03),
            Check::theory("energy found over that brought in", "", 1.0, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.0, 0.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let law = Law::Elastic {
        young: YOUNG,
        poisson: 0.0,
    };
    let body = |name, from, size| {
        let mesh = bar(from, LENGTH, SIDE, size);
        Body::new(name, mesh, law.clone(), DENSITY)
    };
    let first = body("First", 0.0, size).moving([SPEED, 0.0, 0.0]);
    let bodies = vec![first, body("Second", LENGTH, 0.8 * size)];
    let together = hand::bar_contact_time(YOUNG, DENSITY, LENGTH);
    let mut settings = Settings::until(1.5 * together);
    settings.samples = 1000;
    settings.frames = 0;
    let study = Study::new(bodies, settings);
    let out = follow(&study)?;
    let values = vec![
        out.history[out.history.len() - 1].speed[1][0],
        passes(&out, 0.5 * SPEED, |h| h.speed[1][0]),
        balance(&out),
    ];
    Ok(measured(&study, values))
}
