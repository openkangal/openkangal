// SPDX-License-Identifier: AGPL-3.0-or-later
//! A melt that freezes from a cold wall (Neumann's solution for a half
//! space). Solid and liquid have the same conductivity and heat capacity.

use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, mean_at, run_of, HeatCase};
use crate::sample::near;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{FaceAction, HeatMaterial, Melting, ZERO_CELSIUS};
use std::f64::consts::PI;

const LENGTH: f64 = 120.0;
const SIDE: f64 = 4.0;
const CONDUCTIVITY: f64 = 50.0;
const CAPACITY: f64 = 3.0;
const LATENT: f64 = 600.0;
const WALL: f64 = 20.0;
const MELTS: f64 = 620.0;
const START: f64 = 720.0;
const TIME: f64 = 40.0;
/// Where the temperature is read, mm from the wall.
const AT: f64 = 20.0;

/// The error function by Simpson's rule; `x` from 0 to about 3.
fn erf(x: f64) -> f64 {
    const N: usize = 400;
    let f = |i: usize| (-(x * i as f64 / N as f64).powi(2)).exp();
    let inner: f64 = (1..N)
        .map(|i| f(i) * if i % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    2.0 / PI.sqrt() * x / N as f64 / 3.0 * (f(0) + inner + f(N))
}

/// The place of the front over `2 √(a t)`: there the heat that arrives and
/// the latent heat are what the solid takes away.
fn front() -> f64 {
    let left = |l: f64| {
        let e = (l * l).exp() * PI.sqrt() * l;
        let solid = CAPACITY * (MELTS - WALL) / (erf(l) * e);
        solid - CAPACITY * (START - MELTS) / ((1.0 - erf(l)) * e) - LATENT
    };
    let (mut low, mut high) = (0.01, 3.0);
    for _ in 0..80 {
        let l = 0.5 * (low + high);
        if left(l) > 0.0 {
            low = l;
        } else {
            high = l;
        }
    }
    low
}

pub fn problem() -> Problem {
    let (l, a) = (front(), CONDUCTIVITY / CAPACITY);
    let share = erf(AT / (2.0 * (a * TIME).sqrt())) / erf(l);
    let root = (TIME / (PI * a)).sqrt();
    let heat = SIDE * SIDE * 2.0 * CONDUCTIVITY * (MELTS - WALL) / erf(l) * root;
    Problem {
        id: "freezing-melt",
        title: "Melt that freezes from a wall",
        physics: Physics::Thermal,
        about: "A long bar of melt at 720 °C whose end is suddenly at 20 °C; it freezes at 620 °C, here within one degree.",
        source: Source::ClosedForm("Neumann's solution for a half space"),
        inputs: vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side", SIDE, "mm"),
            Input::new("conductivity", CONDUCTIVITY, "W/(m K)"),
            Input::new("heat capacity", CAPACITY, "mJ/(mm³ K)"),
            Input::new("latent heat", LATENT, "mJ/mm³"),
            Input::new("time", TIME, "s"),
        ],
        checks: vec![
            Check::exact("temperature at 20 mm", "°C", WALL + share * (MELTS - WALL), 0.01),
            Check::exact("heat taken out", "J", 1e-3 * heat, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 2.5, 1.6],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // Two pieces, so there are nodes where the temperature is read.
    let bar = |from: f64, to: f64| Part::slab(&rectangle(SIDE, SIDE), from, to);
    let (near_wall, rest) = (bar(0.0, AT)?, bar(AT, LENGTH)?);
    let begins = MELTS + ZERO_CELSIUS - 0.5;
    let melt = || {
        let melting = Melting {
            begins,
            ends: begins + 1.0,
            heat: LATENT,
        };
        let material = HeatMaterial::new(CONDUCTIVITY).with_capacity(CAPACITY);
        (material.with_melting(melting)).ok_or(VerifyError::NothingToMeasure("a melt"))
    };
    let mut c = HeatCase::default();
    c.body(&near_wall, melt()?, size)?;
    c.body(&rest, melt()?, size)?;
    c.join(
        [near_wall.end()?, rest.start()?],
        kangal_analysis::heat::Pass::Perfect,
    );
    c.act(
        0,
        &[near_wall.start()?],
        FaceAction::Temperature(celsius(WALL)),
    );
    let h = c.until(TIME, START)?;
    let t = h.temperature.values(h.temperature.len() - 1);
    let there = mean_at(&h.nodes, &t, "the section at 20 mm", |p| near(p.z, AT))?;
    Ok(run_of(
        h.elements,
        &h.nodes,
        vec![there, -1e-3 * h.conditions[0]],
    ))
}
