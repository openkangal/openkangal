// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slice of a coaxial line: `C = 2 π ε L / ln(b/a)`, `E(a) = V / (a ln(b/a))`.

use crate::electric::{insulator, mean_on, run_of, FieldCase, EPSILON_0};
use crate::geometry::{circle, polygon, Part};
use crate::sample::near;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::electro::{Cut, Gives, MadeOf};
use std::f64::consts::TAU;

const WIRE: f64 = 2.0;
const SHELL: f64 = 7.0;
const LENGTH: f64 = 3.0;
const FILLED: f64 = 2.3;
const VOLTAGE: f64 = 1000.0;

pub fn problem() -> Problem {
    let log = (SHELL / WIRE).ln();
    let capacitance = TAU * EPSILON_0 * FILLED * LENGTH / log;
    Problem {
        id: "coaxial-line",
        title: "Slice of a coaxial line",
        physics: Physics::Electric,
        about: "A round wire in an insulating tube whose outside is grounded; the room ends flat at both ends of the slice.",
        source: Source::ClosedForm("the field of an infinite line charge between two cylinders"),
        inputs: vec![
            Input::new("radius of the wire", WIRE, "mm"),
            Input::new("radius of the shell", SHELL, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("relative permittivity", FILLED, ""),
            Input::new("voltage", VOLTAGE, "V"),
        ],
        checks: vec![
            Check::exact("capacitance", "pF", 1e12 * capacitance, 0.015),
            Check::exact("field at the wire", "V/mm", VOLTAGE / (WIRE * log), 0.04),
        ],
        status: Status::Solved(Method {
            sizes: &[1.0, 0.6, 0.4],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let wire = Part::extruded(&[circle(0.0, 0.0, WIRE)], LENGTH)?;
    let wall = [[WIRE, 0.0], [SHELL, 0.0], [SHELL, LENGTH], [WIRE, LENGTH]];
    let tube = Part::turned(&polygon(&wall), TAU)?;
    let mut c = FieldCase::new([Cut::Not, Cut::Not, Cut::Both]);
    c.body(&wire, MadeOf::Conductor, size);
    c.body(&tube, MadeOf::Insulator(insulator(FILLED)), size);
    c.charge(0, wire.end()?, Gives::Voltage(VOLTAGE));
    c.charge(1, tube.side(1)?, Gives::Voltage(0.0));
    let r = c.field()?;
    let on_wire = |p: glam::DVec3| near(p.truncate().length(), WIRE);
    let field = mean_on(&r, 1, "the wire", on_wire, |i| r.field[i].length())?;
    Ok(run_of(&r, vec![1e12 * r.between(0, 1), field]))
}
