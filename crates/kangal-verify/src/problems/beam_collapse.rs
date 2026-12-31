// SPDX-License-Identifier: AGPL-3.0-or-later
//! A beam of an ideally plastic metal on two supports with a force on its
//! middle section: it collapses when the moment there is the plastic moment
//! `s b h² / 4`, one and a half times that of first yield. Before that the
//! load is taken off once from nine tenths: the middle springs back by the
//! elastic deflection, `F L³ / (3 E I)` for the half beam of length `L` and the
//! force `F` on it.
//!
//! A quarter by symmetry; its middle section slides on the plane of symmetry.
//! The theory is that of a slender beam: a hinge without length and no shear
//! stress. The computed force lies above it, and the less the longer the beam:
//! by 5.2, 3.3 and 2.1 % with half lengths of 10, 20 and 40 heights (four
//! elements over the height). Where the moment is even the theory is exact and
//! the force is met (`even_moment.rs`).

use super::with_steel;
use crate::engine::YOUNG;
use crate::geometry::{rectangle, Part};
use crate::nonlinear::{limit_factor, run_of, History};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{hand, Behaviour, Hardening};
use kangal_analysis::{Action, Axes, Hold};

const LENGTH: f64 = 200.0;
const HEIGHT: f64 = 10.0;
const WIDTH: f64 = 5.0;
const YIELDING: f64 = 240.0;
/// The load taken off again, as a part of the collapse load: past first yield
/// at two thirds.
const BACK_FROM: f64 = 0.9;

fn collapse() -> f64 {
    hand::plastic_moment(WIDTH, HEIGHT, YIELDING) / LENGTH
}

pub fn problem() -> Problem {
    let inertia = WIDTH * HEIGHT.powi(3) / 12.0;
    let spring = BACK_FROM * collapse() * LENGTH.powi(3) / (3.0 * YOUNG * inertia);
    Problem {
        id: "beam-collapse",
        title: "Collapse of a beam",
        physics: Physics::Nonlinear,
        about: "An ideally plastic beam on two supports with a force on its middle section, loaded past first yield, unloaded, and loaded until it collapses; a quarter with sliders.",
        source: Source::ClosedForm("plastic hinge theory"),
        inputs: with_steel(vec![
            Input::new("half length", LENGTH, "mm"),
            Input::new("height", HEIGHT, "mm"),
            Input::new("half width", WIDTH, "mm"),
            Input::new("yield stress", YIELDING, "MPa"),
        ]),
        checks: vec![
            Check::theory("collapse force on the quarter", "N", collapse(), 0.04),
            Check::theory("spring back of the middle", "mm", spring, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.0, 2.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let part = Part::extruded(&rectangle(LENGTH, HEIGHT), WIDTH)?;
    let behaviour = Behaviour::Plastic(Hardening::ideal(YIELDING));
    let force = DVec3::new(0.0, -collapse(), 0.0);
    // The end neither rises nor sinks but turns.
    let support = Hold::Directions {
        axes: Axes::Part,
        values: [None, Some(0.0), None],
    };
    let result = History::new(&part, size, behaviour)
        .hold(Hold::Slide, &[part.side(3)?, part.start()?])
        .hold(support, &[part.side(1)?])
        .load(Action::Force(force), part.side(3)?)
        .follow(DVec3::new(0.0, 0.5 * HEIGHT, 0.0))
        .stage("Past first yield", BACK_FROM)
        .stage("Back", 0.0)
        .stage("Collapse", 1.2)
        .solve()?;
    let middle = |stage: usize| result.history[result.steps[stage].history].watched[0][1];
    let values = vec![collapse() * limit_factor(&result), middle(1) - middle(0)];
    Ok(run_of(&result, values))
}
