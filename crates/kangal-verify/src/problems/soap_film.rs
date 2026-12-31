// SPDX-License-Identifier: AGPL-3.0-or-later
//! A soap film between two rings.
//!
//! The least surface between rings of radius `R` at `± h` is the catenoid
//! `r = c cosh(z / c)` with `R = c cosh(h / c)` (the wider of its two
//! solutions). Its area is `2 pi c (h + c sinh(h/c) cosh(h/c))`.

use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_form::{film, Film, Net, Tension};
use std::f64::consts::TAU;

const RADIUS: f64 = 50.0;
const HALF: f64 = 25.0;

/// The radius of the neck, from the wide side by repeating.
fn neck() -> f64 {
    (0..200).fold(RADIUS, |c, _| RADIUS / (HALF / c).cosh())
}

pub fn problem() -> Problem {
    let c = neck();
    let area = TAU * c * (HALF + c * (HALF / c).sinh() * (HALF / c).cosh());
    Problem {
        id: "soap-film",
        title: "Soap film between two rings",
        physics: Physics::Form,
        about: "Two rings of the same size facing each other, with the least surface between.",
        source: Source::ClosedForm("Catenoid"),
        inputs: vec![
            Input::new("radius of the rings", RADIUS, "mm"),
            Input::new("half their distance", HALF, "mm"),
        ],
        checks: vec![
            Check::exact("radius of the neck", "mm", c, 0.005),
            Check::exact("area", "mm²", area, 0.005),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 2.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // An even number of cells across, so that a row lies at the neck.
    let rows = 2 * (HALF / size).round() as usize + 1;
    let around = (TAU * RADIUS / size).round() as usize;
    let ring = |z: f64| -> Vec<DVec3> {
        (0..around)
            .map(|n| {
                let a = TAU * n as f64 / around as f64;
                DVec3::new(RADIUS * a.cos(), RADIUS * a.sin(), z)
            })
            .collect()
    };
    let failed = |e: kangal_form::NetError| VerifyError::Engine(e.to_string());
    let net = Net::between(&ring(-HALF), &ring(HALF), rows, true).map_err(failed)?;
    let found = film(&net, &Film::new(Tension::Even(1.0)), &|| false).map_err(failed)?;
    let p = found.net.at(rows / 2, 0);
    Ok(Run {
        elements: found.net.triangles.len(),
        nodes: found.net.points.len(),
        values: vec![p.x.hypot(p.y), found.area],
    })
}
