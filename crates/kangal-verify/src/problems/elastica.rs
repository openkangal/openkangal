// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin cantilever bent far over by a force that keeps its direction: the
//! elastica of Bisshopp and Drucker (1945) at `F L² / (E I) = 4`. The end
//! goes 0.3289 of the length towards the clamp and 0.6700 of it across.
//! The theory leaves out shear and the stretch of the axis, both about
//! `(h / L)²`.

use super::with_steel;
use crate::engine::YOUNG;
use crate::geometry::{rectangle, Part};
use crate::nonlinear::{run_of, History};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{hand, Behaviour};
use kangal_analysis::{Action, Hold};

const LENGTH: f64 = 100.0;
const HEIGHT: f64 = 2.0;
const WIDTH: f64 = 2.0;
const RATIO: f64 = 4.0;

/// The bending stiffness.
fn stiffness() -> f64 {
    YOUNG * WIDTH * HEIGHT.powi(3) / 12.0
}

fn force() -> f64 {
    RATIO * stiffness() / (LENGTH * LENGTH)
}

pub fn problem() -> Problem {
    let [back, across] = hand::large_deflection(LENGTH, stiffness(), force());
    Problem {
        id: "elastica",
        title: "Cantilever bent far over",
        physics: Physics::Nonlinear,
        about: "A thin elastic cantilever under a force at its end that keeps its direction, bent through more than half a right angle.",
        source: Source::ClosedForm("elastica, Bisshopp and Drucker 1945"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("force", force(), "N"),
        ]),
        checks: vec![
            Check::theory("way of the end across", "mm", across, 0.01),
            Check::theory("way of the end towards the clamp", "mm", back, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[3.0, 2.0, 1.4],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, HEIGHT), WIDTH)?;
    let result = History::new(&part, size, Behaviour::Elastic)
        .large()
        .hold(Hold::Clamp, &[part.side(3)?])
        .load(Action::Force(DVec3::new(0.0, force(), 0.0)), part.side(1)?)
        .stage("Bending", 1.0)
        .solve()?;
    // The end face turns; its middle is the end of the axis.
    let f = crate::nonlinear::fields_after(&result, 0);
    let end = |axis: fn(DVec3) -> f64| {
        crate::sample::mean(
            &f,
            "the edges of the end",
            |p| {
                crate::sample::near(p.x, LENGTH)
                    && crate::sample::near(p.z, 0.0)
                    && (crate::sample::near(p.y, 0.0) || crate::sample::near(p.y, HEIGHT))
            },
            |i| axis(f.displacement[i]),
        )
    };
    Ok(run_of(&result, vec![end(|u| u.y)?, -end(|u| u.x)?]))
}
