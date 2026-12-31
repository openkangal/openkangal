// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water between two open tanks joined by a pipe swings with
//! `ω² = g A / L (1/A1 + 1/A2)`. The pipe is so wide for its friction that a
//! quarter of a period brings the levels even.

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_network::part::Passage;
use kangal_network::{Part, Store};
use std::f64::consts::PI;

const SURFACE: f64 = 0.02;
const LENGTH: f64 = 5.0;
const AREA: f64 = 0.0079;
const G: f64 = 9.80665;
/// Levels at the start, m.
const LEVELS: [f64; 2] = [1.2, 1.0];

fn rate() -> f64 {
    (G * AREA / LENGTH * 2.0 / SURFACE).sqrt()
}

pub fn problem() -> Problem {
    // At a third of a quarter: cos 30° of the difference is left, and the
    // water runs with half of its largest speed.
    let moved = 0.5 * (LEVELS[0] - LEVELS[1]) * SURFACE * rate() * 0.5;
    Problem {
        id: "swinging-water",
        title: "Water that swings between two tanks",
        physics: Physics::Flow,
        about:
            "The levels of two open tanks start 0.2 m apart; a pipe without friction joins them.",
        source: Source::ClosedForm("a mass of water on two springs of its own weight"),
        inputs: vec![
            Input::new("surface of each tank", SURFACE, "m2"),
            Input::new("length of the pipe", LENGTH, "m"),
            Input::new("area of the pipe", AREA, "m2"),
        ],
        checks: vec![
            Check::exact(
                "difference of the levels",
                "m",
                (LEVELS[0] - LEVELS[1]) * (PI / 6.0).cos(),
                5e-3,
            ),
            Check::exact("flow", "l/s", 1000.0 * moved, 5e-3),
        ],
        status: in_time(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let mut net = water();
    let [a, b] = LEVELS.map(|level| {
        let store = Store::Surface {
            area: SURFACE,
            level,
            temperature: WARM,
        };
        net.node("tank", store)
    });
    let pipe = Passage {
        area: AREA,
        // As good as no friction.
        ..Passage::tube(LENGTH, 1e4)
    };
    net.link("pipe", a, b, Part::Passage(pipe));
    let out = follow(&net, PI / 6.0 / rate(), size)?;
    let end = &out.moments[1];
    let apart = (end.nodes[a].pressure - end.nodes[b].pressure) / (998.0 * G);
    let flow = 1000.0 * end.links[0].mass / 998.0;
    Ok(measured(&net, &out, vec![apart, flow]))
}
