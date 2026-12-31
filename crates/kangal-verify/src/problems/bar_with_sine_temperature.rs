// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar whose end follows a sine: the published benchmark NAFEMS T3.
//!
//! 0.1 m long, 35 W/(m·K), 7200 kg/m³, 440.5 J/(kg·K), at 0 °C first; one end
//! stays there, the other is `100 sin(pi t / 40)` °C warm. After 32 s the
//! target at 0.08 m is 36.60 °C.

use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, mean_at, run_of, HeatCase};
use crate::sample::near;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{Amount, FaceAction, HeatMaterial, ZERO_CELSIUS};
use std::f64::consts::PI;

const LENGTH: f64 = 100.0;
const SIDE: f64 = 10.0;
/// Where the target is.
const AT: f64 = 80.0;
const END: f64 = 32.0;

pub fn problem() -> Problem {
    Problem {
        id: "nafems-t3",
        title: "Bar with a varying end temperature",
        physics: Physics::Thermal,
        about: "NAFEMS T3: one-dimensional heat flow in a bar whose end temperature follows a sine; the temperature near that end after 32 s.",
        source: Source::Benchmark("NAFEMS T3"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("conductivity", 35.0, "W/(m K)"),
            Input::new("density", 7200.0, "kg/m³"),
            Input::new("heat capacity", 440.5, "J/(kg K)"),
        ],
        checks: vec![Check::theory("temperature after 32 s", "°C", 36.60, 0.01)],
        status: Status::Solved(Method {
            sizes: &[10.0, 5.0],
            judged_from: 0,
            solve,
        }),
    }
}

/// The value at the target comes from a parabola through the nodes around
/// it.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, SIDE), SIDE)?;
    let material = HeatMaterial::new(35.0).with_capacity(7.2e-6 * 440.5e3);
    let mut c = HeatCase::default();
    let b = c.body(&part, material, size)?;
    let sine = |i: u32| {
        let t = 0.2 * f64::from(i);
        [t, ZERO_CELSIUS + 100.0 * (PI * t / 40.0).sin()]
    };
    let wave = Amount::Table((0..=160).map(sine).collect());
    c.act(b, &[part.side(3)?], FaceAction::Temperature(celsius(0.0)));
    c.act(b, &[part.side(1)?], FaceAction::Temperature(wave));
    let r = c.until(END, 0.0)?;
    let t = r.temperature.values(0);
    let rows: Vec<_> = (r.nodes.iter().zip(t.iter()))
        .filter(|(p, _)| (p.x - AT).abs() < 0.8 * SIDE)
        .map(|(p, t)| ([1.0, p.x - AT, (p.x - AT).powi(2)], *t))
        .collect();
    let [at, _, _] = crate::fit::least_squares(&rows)
        .ok_or(VerifyError::NothingToMeasure("the place of the target"))?;
    // The cold end shows that the scale is right.
    let cold = mean_at(&r.nodes, &t, "the cold end", |p| near(p.x, 0.0))?;
    Ok(run_of(r.elements, &r.nodes, vec![at - ZERO_CELSIUS - cold]))
}
