// SPDX-License-Identifier: AGPL-3.0-or-later
//! An ideally plastic beam with an even moment over its middle, bent past
//! first yield, let go, and bent until it collapses.
//!
//! With an even moment every section of the middle is the same, so hinge
//! theory needs no assumption about the length of the hinge: the limit is
//! `s b h² / 4` exactly. At the moment `M` between first yield `M1` and one and
//! a half times that the curvature is `k = k1 / sqrt(3 - 2 M / M1)`; the
//! release is elastic and leaves `k - k1 M / M1` (springback).
//!
//! A quarter by symmetry. The force stands on a low step beyond the middle
//! part, so its face is one of the part.

use super::with_steel;
use crate::engine::YOUNG;
use crate::geometry::{polygon, Part};
use crate::nonlinear::{limit_factor, run_of, History};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{hand, Behaviour, Hardening};
use kangal_analysis::{Action, Axes, Hold};

/// The middle part, the end of the step, and the support.
const MIDDLE: f64 = 60.0;
const STEP: f64 = 80.0;
const LENGTH: f64 = 100.0;
const HEIGHT: f64 = 10.0;
const WIDTH: f64 = 5.0;
const YIELDING: f64 = 240.0;
/// The moment before the release, against that of first yield.
const BENT: f64 = 1.3;
/// The curvature is read from the axis between the middle and here, clear of
/// the step.
const READ: f64 = 40.0;

fn arm() -> f64 {
    LENGTH - 0.5 * (MIDDLE + STEP)
}

fn collapse() -> f64 {
    hand::plastic_moment(WIDTH, HEIGHT, YIELDING) / arm()
}

pub fn problem() -> Problem {
    let first = 2.0 * YIELDING / (YOUNG * HEIGHT);
    let bent = first / (3.0 - 2.0 * BENT).sqrt();
    Problem {
        id: "even-moment",
        title: "Beam under an even moment, with springback",
        physics: Physics::Nonlinear,
        about: "An ideally plastic beam bent by two forces: past first yield, let go, and loaded until it collapses; a quarter with sliders.",
        source: Source::ClosedForm("bending of an ideally plastic rectangular section"),
        inputs: with_steel(vec![
            Input::new("half of the middle part", MIDDLE, "mm"),
            Input::new("middle to support", LENGTH, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("half width", WIDTH, "mm"),
            Input::new("yield stress", YIELDING, "MPa"),
            Input::new("moment before the release over that of first yield", BENT, ""),
        ]),
        checks: vec![
            Check::theory("collapse force", "N", collapse(), 0.02),
            Check::theory("curvature under load", "1/mm", bent, 0.03),
            Check::theory("curvature after the release", "1/mm", bent - BENT * first, 0.06),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.0, 2.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let (h, top) = (HEIGHT, HEIGHT + 2.0);
    let profile = polygon(&[
        [0.0, 0.0],
        [LENGTH, 0.0],
        [LENGTH, h],
        [STEP, h],
        [STEP, top],
        [MIDDLE, top],
        [MIDDLE, h],
        [0.0, h],
    ]);
    let part = Part::extruded(&profile, WIDTH)?;
    let support = Hold::Directions {
        axes: Axes::Part,
        values: [None, Some(0.0), None],
    };
    let force = DVec3::new(0.0, -collapse(), 0.0);
    // First yield is at two thirds of the collapse load.
    let result = History::new(&part, size, Behaviour::Plastic(Hardening::ideal(YIELDING)))
        .hold(Hold::Slide, &[part.side(7)?, part.start()?])
        .hold(support, &[part.side(1)?])
        .load(Action::Force(force), part.side(4)?)
        .follow(DVec3::new(0.0, 0.5 * h, 0.0))
        .follow(DVec3::new(READ, 0.5 * h, 0.0))
        .stage("Bending", BENT / 1.5)
        .stage("Release", 0.0)
        .stage("Collapse", 1.2)
        .solve()?;
    let mesh = &result.steps[0].field.nodes;
    // The nearest nodes were followed: their own places count.
    let near = |x: f64| {
        let at = DVec3::new(x, 0.5 * h, 0.0);
        let all = mesh.iter();
        all.min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
            .map_or(x, |p| p.x)
    };
    let (a, b) = (near(0.0), near(READ));
    let curvature = |stage: usize| {
        let w = &result.history[result.steps[stage].history].watched;
        2.0 * (w[1][1] - w[0][1]) / (b * b - a * a)
    };
    let values = vec![
        collapse() * limit_factor(&result),
        curvature(0),
        curvature(1),
    ];
    Ok(run_of(&result, values))
}
