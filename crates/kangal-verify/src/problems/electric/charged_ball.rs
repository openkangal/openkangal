// SPDX-License-Identifier: AGPL-3.0-or-later
//! An insulating ball charged evenly all through, alone in space. By the law
//! of Gauss the potential of its skin is `Q / (4 π ε0 a)`, the field just
//! inside `Q / (4 π ε a²)`, the energy `Q² / (8 π ε0 a) (1 + 1/(5 k))`.

use crate::electric::{insulator, mean_on, run_of, FieldCase, EPSILON_0};
use crate::geometry::{line, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec2;
use kangal_analysis::electro::{Cut, Gives, MadeOf};
use kangal_kernel::profile::Curve2;
use std::f64::consts::{PI, TAU};

const RADIUS: f64 = 10.0;
const FILLED: f64 = 3.0;
/// C.
const CHARGE: f64 = 2e-9;

pub fn problem() -> Problem {
    let potential = CHARGE / (4.0 * PI * EPSILON_0 * RADIUS);
    let energy = 0.5 * CHARGE * potential * (1.0 + 1.0 / (5.0 * FILLED));
    Problem {
        id: "charged-ball",
        title: "Ball with charge all through",
        physics: Physics::Electric,
        about: "An insulating ball in open space, charged evenly; the room of the computation ends at twice its radius.",
        source: Source::ClosedForm("the law of Gauss"),
        inputs: vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("relative permittivity", FILLED, ""),
            Input::new("charge", 1e9 * CHARGE, "nC"),
        ],
        checks: vec![
            Check::exact("potential of the skin", "V", potential, 0.01),
            Check::exact("energy", "µJ", 1e6 * energy, 0.01),
            Check::exact("field inside the skin", "V/mm", potential / RADIUS / FILLED, 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 3.0, 2.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let (from, to) = (DVec2::new(0.0, -RADIUS), DVec2::new(0.0, RADIUS));
    let arc = Curve2::Arc {
        center: DVec2::ZERO,
        start: from,
        end: to,
    };
    let ball = Part::turned(&[arc, line(to, from)], TAU)?;
    let mut c = FieldCase::new([Cut::Not; 3]);
    c.body(&ball, MadeOf::Insulator(insulator(FILLED)), size);
    c.charge(0, ball.side(0)?, Gives::ChargeInside(CHARGE));
    let r = c.field()?;
    let mean = |of: &dyn Fn(usize) -> f64| mean_on(&r, 0, "the skin", |_| true, of);
    let potential = mean(&|i| r.potential[i])?;
    let field = mean(&|i| r.field[i].length())?;
    Ok(run_of(&r, vec![potential, 1e6 * r.energy, field]))
}
