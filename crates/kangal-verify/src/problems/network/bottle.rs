// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bottle of gas empties through a choked hole, without heat from its
//! wall: `p = p0 (1 + (γ-1)/2 k t)^(-2γ/(γ-1))`, `T = T0 (1 + (γ-1)/2 k t)^-2`
//! with k the part of its mass that leaves in a second at the start.

use super::*;
use crate::{Check, Input, Method, Physics, Source, Status};
use kangal_network::part::Restriction;
use kangal_network::{Gas, Heat, Part, Store};

const VOLUME: f64 = 0.01;
const PRESSURE: f64 = 1e6;
const AREA: f64 = 1e-5;
const TIME: f64 = 5.0;
const GAMMA: f64 = 1.4;
const R: f64 = 287.05;

fn base() -> f64 {
    let choked = (GAMMA / (R * WARM)).sqrt() * (2.0 / (GAMMA + 1.0)).powf(3.0);
    let rate = AREA * choked * R * WARM / VOLUME;
    1.0 + 0.5 * (GAMMA - 1.0) * rate * TIME
}

pub fn problem() -> Problem {
    Problem {
        id: "emptying-bottle",
        title: "Bottle of air that empties",
        physics: Physics::Flow,
        about: "Air of 10 bar leaves a bottle of ten litres through a choked hole.",
        source: Source::ClosedForm("a perfect gas that expands without heat"),
        inputs: vec![
            Input::new("volume", VOLUME, "m3"),
            Input::new("pressure at the start", PRESSURE, "Pa"),
            Input::new("area of the hole", AREA, "m2"),
            Input::new("time", TIME, "s"),
        ],
        checks: vec![
            Check::exact("pressure", "Pa", PRESSURE * base().powi(-7), 5e-3),
            Check::exact("temperature", "K", WARM * base().powi(-2), 5e-3),
        ],
        // The errors of all steps go the same way: at 1e-3 a step twenty of them are 0.8 %.
        status: Status::Solved(Method {
            sizes: &[1e-3, 1e-5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let mut net = Network::new(Substance::Gas(Gas {
        heat: Heat::Constant(3.5 * R),
        ..Gas::AIR
    }));
    let store = Store::Filled {
        volume: VOLUME,
        pressure: PRESSURE,
        temperature: WARM,
    };
    let bottle = net.node("bottle", store);
    let out = net.open_end("outside", 1e5, WARM);
    let hole = Part::Restriction(Restriction::hole(AREA));
    net.link("hole", bottle, out, hole);
    let ran = follow(&net, TIME, size)?;
    let end = &ran.moments[1].nodes[bottle];
    let values = vec![end.pressure, end.temperature];
    Ok(measured(&net, &ran, values))
}
