// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shaft that turns in a wide bearing.
//!
//! Between cylinders of radius `a` and `b`, the inner one turning with `w`,
//! the torque per length is `4 pi mu w a² b² / (b² - a²)` while the flow is
//! laminar and steady (Couette).

use crate::flow::{boxed, fluid, run, steady};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Axis, Bore, Case, Condition, Fineness, Joined, Motion, Place, Rod, Wall};
use std::f64::consts::PI;

const INNER: f64 = 0.5;
const OUTER: f64 = 1.0;
const VISCOSITY: f64 = 0.05;

pub fn problem() -> Problem {
    let (a, b) = (INNER * INNER, OUTER * OUTER);
    Problem {
        id: "turning-shaft",
        title: "Shaft turning in a wide bearing",
        physics: Physics::Flow,
        about: "Fluid between two cylinders of which the inner one turns with 1 rad/s.",
        source: Source::ClosedForm("Couette"),
        inputs: vec![
            Input::new("radius of the shaft", 1000.0 * INNER, "mm"),
            Input::new("radius of the bore", 1000.0 * OUTER, "mm"),
            Input::new("viscosity", VISCOSITY, "Pa s"),
        ],
        checks: vec![
            Check::exact(
                "torque per length",
                "N",
                4.0 * PI * VISCOSITY * a * b / (b - a),
                0.02,
            ),
            Check::exact(
                "torque on the bore",
                "N",
                4.0 * PI * VISCOSITY * a * b / (b - a),
                0.02,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5, 31.25],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let rod = |radius, face| Rod {
        through: DVec3::new(0.017, 0.006, 0.0),
        along: DVec3::Z,
        radius,
        face,
    };
    let walls = Joined(vec![Box::new(rod(INNER, 1)), Box::new(Bore(rod(OUTER, 2)))]);
    let half = DVec3::new(1.125, 1.125, 0.5 * h);
    let fine = Fineness::even(h);
    let mesh = boxed(&walls, (-half, half), [false, false, true], &fine)?;
    let shaft = Wall {
        motion: Motion::Turning(Axis {
            through: rod(INNER, 1).through,
            rate: DVec3::Z,
        }),
        ..Wall::default()
    };
    let case = Case::new(fluid(VISCOSITY, 1.0)).with(Place::Wall(1), Condition::Wall(shaft));
    let flow = steady(&mesh, &case)?;
    let torque = |face| {
        let on = |p: Place| p == Place::Wall(face);
        flow.force(on, rod(INNER, 1).through).moment.z.abs() / h
    };
    Ok(run(&mesh, vec![torque(1), torque(2)]))
}
