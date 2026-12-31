// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two streams of water run against each other through a cooler: the
//! effectiveness of a counterflow exchanger, `(1 - e) / (1 - C e)` with
//! `e = exp(-N (1 - C))`.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_network::part::Passage;
use kangal_network::{Arrangement, Curve, Exchanger, Part};

/// kg/s of the warm and the cold stream.
const FLOWS: [f64; 2] = [0.1, 0.2];
const CP: f64 = 4182.0;
/// K at the two inlets.
const INLETS: [f64; 2] = [353.15, 293.15];
/// W/K: two units of the smaller stream.
const CONDUCTANCE: f64 = 2.0 * FLOWS[0] * CP;

fn heat() -> f64 {
    let ratio = FLOWS[0] / FLOWS[1];
    let e = (-2.0 * (1.0 - ratio)).exp();
    let part = (1.0 - e) / (1.0 - ratio * e);
    part * FLOWS[0] * CP * (INLETS[0] - INLETS[1])
}

pub fn problem() -> Problem {
    let warm = INLETS[0] - heat() / (FLOWS[0] * CP);
    Problem {
        id: "counterflow-cooler",
        title: "Counterflow cooler",
        physics: Physics::Flow,
        about: "Hot water of 80 °C is cooled by twice as much water of 20 °C.",
        source: Source::ClosedForm("effectiveness by transfer units"),
        inputs: vec![
            Input::new("warm stream", FLOWS[0], "kg/s"),
            Input::new("cold stream", FLOWS[1], "kg/s"),
            Input::new("heat transfer times area", CONDUCTANCE, "W/K"),
        ],
        checks: vec![
            Check::exact("heat", "W", heat(), 1e-3),
            Check::exact("warm stream behind it", "K", warm, 1e-3),
        ],
        status: once(solve),
    }
}

fn solve(_size: f64) -> Result<Run, VerifyError> {
    let mut net = water();
    let mut links = [0; 2];
    let mut behind = [0; 2];
    for (i, (flow, inlet)) in FLOWS.into_iter().zip(INLETS).enumerate() {
        let before = net.joint("before");
        behind[i] = net.joint("behind");
        let end = net.open_end("end", 1e5, WARM);
        net.sources.push(kangal_network::Source {
            name: "stream".into(),
            node: before,
            flow: Curve::constant(flow),
            temperature: inlet,
            guest: None,
        });
        let way = || Part::Passage(Passage::fitting(0.05, 1.0));
        links[i] = net.link("cooler", before, behind[i], way());
        net.link("outlet", behind[i], end, way());
    }
    net.exchangers.push(Exchanger {
        name: "cooler".into(),
        links,
        conductance: CONDUCTANCE,
        films: None,
        arrangement: Arrangement::Counter,
        body: None,
    });
    let out = settle(&net)?;
    let now = &out.moments[0];
    let values = vec![now.exchangers[0], now.nodes[behind[0]].temperature];
    Ok(measured(&net, &out, values))
}
