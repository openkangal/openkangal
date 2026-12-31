// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lowest resonance of a flat round cavity: the electric field stands
//! along the axis and falls as the Bessel function J0, whose first zero
//! `p = 2.4048` lies at the wall. `f = c p / (2 π a)`, and with walls of
//! copper `Q = Z0 p / (2 Rs (1 + a / h))`, `Rs = √(π f μ0 ρ)`.

use super::{COPPER, LIGHT, Z_0};
use crate::engine::unwatched;
use crate::geometry::{circle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::waves::{
    compute_resonator, Fill, Medium, Metal, Resonances, WaveBody, WaveCase,
};
use kangal_analysis::MeshSpec;
use std::f64::consts::{PI, TAU};

const RADIUS: f64 = 10.0;
const HEIGHT: f64 = 8.0;
/// The first zero of J0.
const ZERO: f64 = 2.404_825_557_695_773;

pub fn problem() -> Problem {
    let frequency = LIGHT * ZERO / (TAU * RADIUS);
    let skin = (PI * frequency * Z_0 / LIGHT * COPPER).sqrt();
    let quality = Z_0 * ZERO / (2.0 * skin * (1.0 + RADIUS / HEIGHT));
    Problem {
        id: "round-cavity",
        title: "Round cavity of copper",
        physics: Physics::Waves,
        about:
            "The air inside a closed can of copper, and the lowest frequency a wave stays in it.",
        source: Source::ClosedForm("Maxwell's equations in a cylinder, by Bessel functions"),
        inputs: vec![
            Input::new("radius", RADIUS, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("resistivity of the wall", COPPER, "ohm mm"),
        ],
        checks: vec![
            Check::exact("frequency", "GHz", 1e-9 * frequency, 0.01),
            Check::exact("quality", "", quality, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.0, 2.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let inside = Part::extruded(&[circle(0.0, 0.0, RADIUS)], HEIGHT)?;
    let case = WaveCase {
        bodies: vec![WaveBody {
            name: "Inside".into(),
            solid: &inside.solid,
            mesh: MeshSpec::of_size(size),
            fill: Fill::Wave(Medium::EMPTY),
            density: None,
        }],
        around: Medium::EMPTY,
        outside: Metal::smooth(COPPER),
        walls: Vec::new(),
        ports: Vec::new(),
        second_order: true,
    };
    let wanted = Resonances {
        count: 1,
        joule: 1e-9,
        phase: 0.0,
    };
    let r = unwatched(|w| compute_resonator(&case, wanted, None, w))?;
    let found = r.modes.first().map(|m| (m.frequency, m.quality));
    let (frequency, quality) = found.unwrap_or_default();
    Ok(Run {
        elements: r.elements,
        nodes: r.unknowns,
        values: vec![1e-9 * frequency, quality.unwrap_or(0.0)],
    })
}
