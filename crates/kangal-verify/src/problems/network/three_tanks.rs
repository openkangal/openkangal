// SPDX-License-Identifier: AGPL-3.0-or-later
//! Three open tanks at different heights whose pipes meet at one point. The
//! friction factor is that of Colebrook; the head where they meet, at which
//! the flows add up to nothing, was found by bisection apart from this
//! program.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_network::part::Passage;
use kangal_network::Part;

/// Height of the surface, m; length, diameter and roughness of the pipe, m.
const PIPES: [[f64; 4]; 3] = [
    [20.0, 100.0, 0.08, 0.24e-3],
    [100.0, 150.0, 0.06, 0.12e-3],
    [40.0, 160.0, 0.04, 0.20e-3],
];
/// l/s towards the point where they meet.
const FLOWS: [f64; 2] = [-14.332, 13.127];

pub fn problem() -> Problem {
    Problem {
        id: "three-tanks",
        title: "Three tanks joined at a point",
        physics: Physics::Flow,
        about: "Water runs from two high tanks through three rough pipes into a low one.",
        source: Source::ClosedForm("Colebrook's friction and the balance of the flows"),
        inputs: vec![
            Input::new("height of the lowest surface", PIPES[0][0], "m"),
            Input::new("height of the highest surface", PIPES[1][0], "m"),
            Input::new("height of the third surface", PIPES[2][0], "m"),
        ],
        checks: vec![
            Check::exact("flow from the lowest tank", "l/s", FLOWS[0], 0.02),
            Check::exact("flow from the highest tank", "l/s", FLOWS[1], 0.02),
        ],
        status: once(solve),
    }
}

fn solve(_size: f64) -> Result<Run, VerifyError> {
    let mut net = water();
    let around = net.ambient;
    let meet = net.joint("where they meet");
    for (i, [height, length, diameter, roughness]) in PIPES.into_iter().enumerate() {
        let pressure = around + 998.0 * 9.80665 * height;
        let tank = net.open_end(&format!("tank {i}"), pressure, WARM);
        let pipe = Passage {
            roughness,
            ..Passage::tube(length, diameter)
        };
        net.link(&format!("pipe {i}"), tank, meet, Part::Passage(pipe));
    }
    let out = settle(&net)?;
    let flow = |i: usize| 1000.0 * out.moments[0].links[i].mass / 998.0;
    Ok(measured(&net, &out, vec![flow(0), flow(1)]))
}
