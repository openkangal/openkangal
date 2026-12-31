// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat through the wall of a tube.
//!
//! The temperature falls with the logarithm of the radius; the heat is
//! `2 pi k L (Ti - To) / ln(b/a)`.

use crate::geometry::{ring_sector, Part};
use crate::heat::{celsius, mean_at, run_of, HeatCase};
use crate::sample::radius;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{FaceAction, HeatMaterial};
use std::f64::consts::{FRAC_PI_2, PI};

const INNER: f64 = 20.0;
const OUTER: f64 = 40.0;
const LENGTH: f64 = 10.0;
/// W/(mm·K).
const CONDUCTIVITY: f64 = 0.05;
const HOT: f64 = 100.0;
const COLD: f64 = 20.0;
const MIDDLE: f64 = 0.5 * (INNER + OUTER);

pub fn problem() -> Problem {
    let ratio = (OUTER / INNER).ln();
    Problem {
        id: "cylinder-wall-heat",
        title: "Heat through the wall of a tube",
        physics: Physics::Thermal,
        about: "A tube with a given temperature inside and outside, steady.",
        source: Source::ClosedForm("radial conduction"),
        inputs: vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("conductivity", CONDUCTIVITY, "W/(mm K)"),
            Input::new("temperature inside", HOT, "°C"),
            Input::new("temperature outside", COLD, "°C"),
        ],
        checks: vec![
            Check::exact(
                "temperature at the middle radius",
                "°C",
                HOT - (HOT - COLD) * (MIDDLE / INNER).ln() / ratio,
                0.002,
            ),
            Check::exact(
                "heat flow",
                "W",
                2.0 * PI * CONDUCTIVITY * LENGTH * (HOT - COLD) / ratio,
                0.005,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

/// A quarter of the tube. The temperature at the middle radius comes from
/// the nodes near it, each carried there along the logarithm.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&ring_sector(INNER, OUTER, 0.0, FRAC_PI_2), LENGTH)?;
    let mut c = HeatCase::default();
    let b = c.body(&part, HeatMaterial::new(1000.0 * CONDUCTIVITY), size)?;
    c.act(b, &[part.side(3)?], FaceAction::Temperature(celsius(HOT)));
    c.act(b, &[part.side(1)?], FaceAction::Temperature(celsius(COLD)));
    let r = c.steady()?;
    let slope = (COLD - HOT) / (OUTER / INNER).ln();
    let carried: Vec<f64> = (r.nodes.iter().zip(&r.temperature))
        .map(|(p, t)| t + slope * (MIDDLE / radius(*p)).ln())
        .collect();
    let near = |p| (radius(p) - MIDDLE).abs() < 0.5 * size;
    Ok(run_of(
        r.elements,
        &r.nodes,
        vec![
            mean_at(&r.nodes, &carried, "the middle radius", near)?,
            4e-3 * r.flows.conditions[0],
        ],
    ))
}
