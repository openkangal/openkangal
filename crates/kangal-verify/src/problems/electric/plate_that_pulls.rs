// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pull between two plates without edges: `F = ε0 A V² / (2 d²)`.

use crate::electric::{run_of, FieldCase, EPSILON_0};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, Gives, MadeOf};

const SIDE: f64 = 20.0;
const GAP: f64 = 4.0;
const PLATE: f64 = 2.0;
const VOLTAGE: f64 = 10_000.0;

pub fn problem() -> Problem {
    // 1 J/mm is 1000 N.
    let force = 1000.0 * EPSILON_0 * SIDE * SIDE * (VOLTAGE / GAP).powi(2) / 2.0;
    Problem {
        id: "plate-that-pulls",
        title: "Pull between two plates",
        physics: Physics::Electric,
        about: "Two square plates at 10 kV; mirrors at their sides leave no edges.",
        source: Source::ClosedForm("the energy of an even field"),
        inputs: vec![
            Input::new("side", SIDE, "mm"),
            Input::new("gap", GAP, "mm"),
            Input::new("voltage", VOLTAGE, "V"),
        ],
        checks: vec![
            Check::exact("pull on the lower plate", "mN", 1e3 * force, 1e-6),
            Check::zero("both pulls together", 1e-6),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let square = rectangle(SIDE, SIDE);
    let low = Part::slab(&square, -PLATE, 0.0)?;
    let high = Part::slab(&square, GAP, GAP + PLATE)?;
    let mut c = FieldCase::new([Cut::Both; 3]);
    c.body(&low, MadeOf::Conductor, size);
    c.body(&high, MadeOf::Conductor, size);
    c.charge(0, low.end()?, Gives::Voltage(0.0));
    c.charge(1, high.start()?, Gives::Voltage(VOLTAGE));
    let r = c.field()?;
    let [a, b] = [0, 1].map(|i| r.of_bodies[i].force);
    Ok(run_of(&r, vec![1e3 * a.z, (a + b).length() / a.length()]))
}
