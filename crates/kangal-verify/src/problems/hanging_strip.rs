// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip that hangs between two level lines under its own weight.
//!
//! Across the lines it is a chain: `z = a (cosh(x / a) - 1)` with
//! `a (cosh(L / a) - 1) = rise`, half its length is `a sinh(L / a)` and the
//! pull in the middle is `a` times the weight.

use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_form::{hang, Hanging, Net};

/// Half the span and the rise.
const HALF: f64 = 50.0;
const RISE: f64 = 30.0;
const WIDE: f64 = 40.0;
const WEIGHT: f64 = 0.02;

/// The chain's `a`, by Newton steps.
fn parameter() -> f64 {
    (0..100).fold(40.0, |a, _| {
        let t = HALF / a;
        let off = a * (t.cosh() - 1.0) - RISE;
        a - off / (t.cosh() - 1.0 - t * t.sinh())
    })
}

pub fn problem() -> Problem {
    let a = parameter();
    Problem {
        id: "hanging-strip",
        title: "Hanging strip",
        physics: Physics::Form,
        about: "A strip between two level lines, found under its own weight for a given rise.",
        source: Source::ClosedForm("Catenary"),
        inputs: vec![
            Input::new("half the span", HALF, "mm"),
            Input::new("rise", RISE, "mm"),
            Input::new("weight", WEIGHT, "N/mm²"),
        ],
        checks: vec![
            Check::exact("area over width", "mm", 2.0 * a * (HALF / a).sinh(), 0.002),
            Check::exact("pull in the middle", "N/mm", a * WEIGHT, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 2.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let line = |x: f64| -> Vec<DVec3> {
        let count = (WIDE / size).round() as usize;
        let at = |n: usize| WIDE * n as f64 / count as f64;
        (0..=count).map(|n| DVec3::new(x, at(n), 0.0)).collect()
    };
    let failed = |e: kangal_form::NetError| VerifyError::Engine(e.to_string());
    let rows = 2 * (HALF / size).round() as usize + 1;
    let net = Net::between(&line(-HALF), &line(HALF), rows, false).map_err(failed)?;
    let hanging = Hanging::new(DVec3::NEG_Z * WEIGHT, RISE);
    let found = hang(&net, &hanging, &|| false).map_err(failed)?;
    Ok(Run {
        elements: found.net.triangles.len(),
        nodes: found.net.points.len(),
        values: vec![
            found.area / WIDE,
            found.forces[found.net.triangles.len() / 2].largest,
        ],
    })
}
