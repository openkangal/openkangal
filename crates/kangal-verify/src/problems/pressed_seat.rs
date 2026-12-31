// SPDX-License-Identifier: AGPL-3.0-or-later
//! A hard block pressed on a soft one, which yields under it, and lifted
//! again. The faces between them can part and are smooth, so both are in even
//! stress and the shortening is known: `s L / E` of both, and
//! `(s - Y) (1 / Et - 1 / E)` of the length of the soft one, which stays.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::nonlinear::run_of;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_nonlinear, Behaviour, Hardening, Nonlinear, Stage,
};
use kangal_analysis::structure::{FaceJoint, Load, StartGap};
use kangal_analysis::{Action, Hold};

const SIDE: f64 = 20.0;
const SOFT: f64 = 10.0;
const HARD: f64 = 20.0;
const YIELDING: f64 = 240.0;
const TANGENT: f64 = 10_000.0;
const STRESS: f64 = 300.0;

fn stays() -> f64 {
    SOFT * (STRESS - YIELDING) * (1.0 / TANGENT - 1.0 / YOUNG)
}

pub fn problem() -> Problem {
    let pressed = (SOFT + HARD) * STRESS / YOUNG + stays();
    Problem {
        id: "pressed-seat",
        title: "Block yielding under a face that can part",
        physics: Physics::Nonlinear,
        about: "A hard block presses on a soft one until that yields, and is let go; the faces between them can part.",
        source: Source::ClosedForm("even stress"),
        inputs: with_steel(vec![
            Input::new("side of the section", SIDE, "mm"),
            Input::new("height of the soft block", SOFT, "mm"),
            Input::new("height of the hard block", HARD, "mm"),
            Input::new("yield stress", YIELDING, "MPa"),
            Input::new("tangent modulus", TANGENT, "MPa"),
            Input::new("stress", STRESS, "MPa"),
        ]),
        checks: vec![
            Check::theory("way of the top when pressed", "mm", pressed, 0.005),
            Check::theory("way of the seat that stays", "mm", stays(), 0.005),
            Check::theory("largest pressure between the faces", "MPa", STRESS, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0, 3.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let soft = Part::slab(&rectangle(SIDE, SIDE), 0.0, SOFT)?;
    let hard = Part::slab(&rectangle(SIDE, SIDE), SOFT, SOFT + HARD)?;
    let mut a = Assembly::default();
    a.body("Soft", &soft, STEEL, size);
    a.body("Hard", &hard, STEEL, 1.3 * size);
    let faces = [on(0, soft.end()?), on(1, hard.start()?)];
    a.join(faces, FaceJoint::Touching, StartGap::Closed);
    let mut planes = vec![on(0, soft.start()?)];
    for (b, part) in [&soft, &hard].into_iter().enumerate() {
        planes.extend([part.side(0)?, part.side(3)?].map(|f| on(b, f)));
    }
    a.hold(Hold::Slide, planes);
    let loads = [Load::Faces {
        action: Action::Force(-DVec3::Z * STRESS * SIDE * SIDE),
        faces: vec![on(1, hard.end()?)],
    }];
    let how = Nonlinear {
        behaviours: vec![
            Behaviour::Plastic(Hardening::bilinear(YIELDING, TANGENT, YOUNG)),
            Behaviour::Elastic,
        ],
        stages: vec![
            Stage::all("Pressing", 1, 1.0),
            Stage::all("Release", 1, 0.0),
        ],
        // Let go, nothing presses the hard block down any more: where it stands
        // says nothing. What stays is seen on the soft one.
        watched: vec![
            (1, DVec3::new(0.0, 0.0, SOFT + HARD)),
            (0, DVec3::new(0.0, 0.0, SOFT)),
        ],
        ..Nonlinear::default()
    };
    let result = unwatched(|w| compute_nonlinear(&a.inner, &loads, &how, w, &mut |_| true))?;
    let down = |k: usize, at: usize| -result.history[result.steps[k].history].watched[at][2];
    let seat = result.steps[0].contacts.first();
    let pressure = seat.map_or(f64::NAN, |c| {
        c.pressure.iter().fold(0.0, |m: f64, p| m.max(p.1))
    });
    Ok(run_of(&result, vec![down(0, 0), down(1, 1), pressure]))
}
