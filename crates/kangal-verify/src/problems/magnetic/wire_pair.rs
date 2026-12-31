// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slice of two long round wires with opposite currents. They push each
//! other apart with `F = μ0 I² h / (2 π d)`; the loop they make has
//! `L = μ0 h / π (ln(d/r) + 1/4)`, the quarter from the field inside them.

use crate::geometry::{circle, Part};
use crate::magnetic::{run_of, MagneticField, COPPER, MU_0};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, MagneticGives, MagneticLaw, WallEdge};
use std::f64::consts::{PI, TAU};

const WIRE: f64 = 2.0;
const APART: f64 = 12.0;
const LENGTH: f64 = 3.0;
const CURRENT: f64 = 1000.0;

pub fn problem() -> Problem {
    // 1 J/mm is 1000 N.
    let force = 1000.0 * MU_0 * CURRENT * CURRENT * LENGTH / (TAU * APART);
    let inductance = MU_0 * LENGTH / PI * ((APART / WIRE).ln() + 0.25);
    Problem {
        id: "wire-pair",
        title: "Two wires with opposite currents",
        physics: Physics::Magnetic,
        about: "A slice of two parallel wires in open space, 1000 A there and back; the field runs along the flat ends of the room.",
        source: Source::ClosedForm("the fields of two endless round wires"),
        inputs: vec![
            Input::new("radius of the wires", WIRE, "mm"),
            Input::new("distance of their axes", APART, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("current", CURRENT, "A"),
        ],
        checks: vec![
            Check::exact("force on one wire", "mN", 1e3 * force, 0.03),
            Check::exact("inductance of the loop", "nH", 1e9 * inductance, 0.02),
            Check::zero("both forces together", 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[1.2, 0.8, 0.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let at = |x: f64| Part::extruded(&[circle(x, 0.0, WIRE)], LENGTH);
    let (left, right) = (at(-0.5 * APART)?, at(0.5 * APART)?);
    let mut c = MagneticField::new([Cut::Not, Cut::Not, Cut::Both], WallEdge::Along);
    for (body, (part, current)) in [(&left, CURRENT), (&right, -CURRENT)]
        .into_iter()
        .enumerate()
    {
        c.body(part, MagneticLaw::Straight(1.0), Some(COPPER), size);
        c.give(body, part.start()?, MagneticGives::In(current));
        c.give(body, part.end()?, MagneticGives::Out);
    }
    let r = c.field()?;
    let l = &r.inductance;
    let loop_of_both = l[0][0] + l[1][1] - 2.0 * l[0][1];
    let [a, b] = [0, 1].map(|i| r.of_bodies[i].force);
    let values = vec![1e3 * b.x, 1e9 * loop_of_both, (a + b).length() / a.length()];
    Ok(run_of(&r, values))
}
