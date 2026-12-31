// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two rings in each other that slide without parting, with a pressure in
//! the inner one.
//!
//! Lamé: together they are one thick ring, and between them the pressure is
//! `p a² (c² - b²) / (b² (c² - a²))` everywhere. The least and the largest
//! one at the nodes show whether a sliding joint on a round face presses
//! evenly.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::geometry::{ring_sector, Part};
use crate::sample::{near, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::structure::{FaceJoint, Load, StartGap};
use kangal_analysis::{Action, Hold};
use std::f64::consts::FRAC_PI_2;

const INNER: f64 = 10.0;
const MIDDLE: f64 = 20.0;
const OUTER: f64 = 32.0;
const LENGTH: f64 = 6.0;
const PRESSURE: f64 = 60.0;

fn between() -> f64 {
    let (a, b, c) = (INNER.powi(2), MIDDLE.powi(2), OUTER.powi(2));
    PRESSURE * a * (c - b) / (b * (c - a))
}

pub fn problem() -> Problem {
    Problem {
        id: "sliding-rings",
        title: "Rings that slide in each other",
        physics: Physics::Static,
        about: "A ring in another one, joined so that they slide but do not part, with a pressure inside; a quarter with sliders on the planes of symmetry.",
        source: Source::ClosedForm("Lamé (plane stress)"),
        inputs: with_steel(vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("radius between the rings", MIDDLE, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("pressure inside", PRESSURE, "MPa"),
        ]),
        checks: vec![
            Check::exact("least pressure between the rings", "MPa", between(), 0.04),
            Check::exact("largest pressure between the rings", "MPa", between(), 0.04),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.5, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let sector =
        |from: f64, to: f64| Part::extruded(&ring_sector(from, to, 0.0, FRAC_PI_2), LENGTH);
    let parts = [sector(INNER, MIDDLE)?, sector(MIDDLE, OUTER)?];
    let mut a = Assembly::default();
    a.body("Inner", &parts[0], STEEL, size);
    a.body("Outer", &parts[1], STEEL, 1.3 * size);
    let fit = [on(0, parts[0].side(1)?), on(1, parts[1].side(3)?)];
    a.join(fit, FaceJoint::Sliding, StartGap::Closed);
    let mut planes = Vec::new();
    for (b, part) in parts.iter().enumerate() {
        planes.extend([part.side(0)?, part.side(2)?, part.start()?].map(|f| on(b, f)));
    }
    a.hold(Hold::Slide, planes);
    let load = Load::Faces {
        action: Action::Pressure(PRESSURE),
        faces: vec![on(0, parts[0].side(3)?)],
    };
    let (r, f) = a.solve(&[load])?;
    let on_fit = (0..f.nodes.len()).filter(|i| near(radius(f.nodes[*i]), MIDDLE));
    let (least, most) = on_fit.fold((f64::MAX, 0.0f64), |(l, m), i| {
        (l.min(r.pressure[i]), m.max(r.pressure[i]))
    });
    Ok(f.run(vec![least, most]))
}
