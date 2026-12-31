// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thick tube held along its axis, under a pressure inside for a long time
//! while it creeps as `B s^n`. The stress moves from Lamé's to that of steady
//! creep (Bailey), which does not depend on `B`: with `m = 2 / n` and
//! `k = (b / a)^m - 1`
//!
//! `radial = -p ((b / r)^m - 1) / k`, `hoop = p (1 - (1 - m) (b / r)^m) / k`,
//!
//! so the hoop stress is largest outside when `n > 2`. The bore then opens at
//! the steady rate `sqrt(3)/2 B (sqrt(3) p / (n k))^n b² / a`.

use super::with_steel;
use crate::geometry::{ring_sector, Part};
use crate::nonlinear::{fields_after, run_of, History};
use crate::sample::{hoop, mean, near, radius};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{Behaviour, Creep, Stage};
use kangal_analysis::{Action, Hold};
use std::f64::consts::FRAC_PI_2;

const INNER: f64 = 100.0;
const OUTER: f64 = 200.0;
const LENGTH: f64 = 25.0;
const PRESSURE: f64 = 40.0;
/// B, 1/h for a stress in MPa, and n.
const FACTOR: f64 = 1e-12;
const EXPONENT: f64 = 4.0;
/// Long enough for the stress to settle, and a further time over which the
/// rate is read.
const HOURS: f64 = 20_000.0;
const MORE: f64 = 5_000.0;

fn steady_hoop(r: f64) -> f64 {
    let m = 2.0 / EXPONENT;
    let k = (OUTER / INNER).powf(m) - 1.0;
    PRESSURE * (1.0 - (1.0 - m) * (OUTER / r).powf(m)) / k
}

/// How fast the bore opens in the end, mm/h.
fn opening() -> f64 {
    let (n, k) = (EXPONENT, (OUTER / INNER).powf(2.0 / EXPONENT) - 1.0);
    // Plane strain: the equivalent stress is sqrt(3)/2 (hoop - radial), the
    // hoop strain rate sqrt(3)/2 of the equivalent one, and it falls as 1/r².
    let outside = 3f64.sqrt() * PRESSURE / (n * k);
    0.5 * 3f64.sqrt() * FACTOR * outside.powf(n) * OUTER * OUTER / INNER
}

pub fn problem() -> Problem {
    Problem {
        id: "creeping-tube",
        title: "Tube creeping under pressure",
        physics: Physics::Nonlinear,
        about: "A tube held along its axis that creeps under a pressure inside until its stress no longer changes; a quarter with sliders.",
        source: Source::ClosedForm("Bailey, steady creep of a thick tube"),
        inputs: with_steel(vec![
            Input::new("inner radius", INNER, "mm"),
            Input::new("outer radius", OUTER, "mm"),
            Input::new("length", LENGTH, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
            Input::new("creep factor", FACTOR, "1/h"),
            Input::new("creep exponent", EXPONENT, ""),
            Input::new("time", HOURS + MORE, "h"),
        ]),
        checks: vec![
            Check::exact("hoop stress in the bore", "MPa", steady_hoop(INNER), 0.05),
            Check::exact("hoop stress outside", "MPa", steady_hoop(OUTER), 0.03),
            Check::exact("opening of the bore", "mm/h", opening(), 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[25.0, 16.0, 10.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&ring_sector(INNER, OUTER, 0.0, FRAC_PI_2), LENGTH)?;
    let behaviour = Behaviour::Creeping {
        creep: Creep::steady(FACTOR, EXPONENT),
        hardening: None,
    };
    let mut history = History::new(&part, size, behaviour)
        .hold(
            Hold::Slide,
            &[part.side(0)?, part.side(2)?, part.start()?, part.end()?],
        )
        .load(Action::Pressure(PRESSURE), part.side(3)?)
        .follow(DVec3::new(INNER, 0.0, 0.0))
        .stage("Pressure", 1.0);
    for (name, hours) in [("Settling", HOURS), ("Steady", MORE)] {
        history
            .how
            .stages
            .push(Stage::all(name, 1, 1.0).lasting(hours));
    }
    let result = history.solve()?;
    let f = fields_after(&result, 2);
    let at = |r: f64, name: &'static str| {
        mean(
            &f,
            name,
            |p| near(radius(p), r),
            |i| hoop(&f.stress[i], f.nodes[i]),
        )
    };
    let bore = |stage: usize| result.history[result.steps[stage].history].watched[0][0];
    let values = vec![
        at(INNER, "the bore")?,
        at(OUTER, "the outside")?,
        (bore(2) - bore(1)) / MORE,
    ];
    Ok(run_of(&result, values))
}
