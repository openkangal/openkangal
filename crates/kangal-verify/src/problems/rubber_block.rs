// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block of Mooney-Rivlin rubber drawn to twice its length with free sides:
//! the pull over the first area is `2 (l - 1 / l²) (c10 + c01 / l)` when the
//! volume is kept. The bulk modulus is 2500 times the shear modulus, which
//! changes the pull by less than a thousandth.

use crate::geometry::{rectangle, Part};
use crate::nonlinear::{fields_after, run_of, History};
use crate::sample::{mean, near};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::structure::nonlinear::{hand, Behaviour, Rubber};
use kangal_analysis::{Axes, Hold};

const LENGTH: f64 = 30.0;
const SIDE: f64 = 20.0;
const C10: f64 = 0.3;
const C01: f64 = 0.1;
const BULK: f64 = 2_000.0;
const STRETCH: f64 = 2.0;

pub fn problem() -> Problem {
    let pull = hand::rubber_pull(C10, C01, STRETCH);
    Problem {
        id: "rubber-block",
        title: "Rubber drawn to twice its length",
        physics: Physics::Nonlinear,
        about: "A block of nearly incompressible Mooney-Rivlin rubber, its end moved until it is twice as long; an eighth with sliders.",
        source: Source::ClosedForm("Mooney 1940, Rivlin 1948"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("first constant", C10, "MPa"),
            Input::new("second constant", C01, "MPa"),
            Input::new("bulk modulus", BULK, "MPa"),
        ],
        checks: vec![
            Check::theory("force at the end", "N", pull * SIDE * SIDE, 0.002),
            Check::theory("true stress along the pull", "MPa", pull * STRETCH, 0.002),
        ],
        status: Status::Solved(Method {
            sizes: &[10.0, 7.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, SIDE), SIDE)?;
    let rubber = Behaviour::Rubber {
        energy: Rubber::mooney(C10, C01),
        bulk: BULK,
    };
    let drawn = Hold::Directions {
        axes: Axes::Part,
        values: [Some((STRETCH - 1.0) * LENGTH), None, None],
    };
    let result = History::new(&part, size, rubber)
        .large()
        .hold(drawn, &[part.side(1)?])
        .hold(Hold::Slide, &[part.side(0)?, part.side(3)?, part.start()?])
        .stage("Drawing", 1.0)
        .solve()?;
    let f = fields_after(&result, 0);
    let force = result.steps[0].field.reactions[0].force.x;
    let stress = mean(&f, "the end", |p| near(p.x, LENGTH), |i| f.stress[i][0])?;
    Ok(run_of(&result, vec![force, stress]))
}
