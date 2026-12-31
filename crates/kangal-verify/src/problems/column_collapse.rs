// SPDX-License-Identifier: AGPL-3.0-or-later
//! A slender column of an ideally plastic metal, clamped at its foot, a little
//! crooked in its first buckling shape. Two parts of its way are known:
//!
//! * elastic: the crookedness grows as `w0 / (1 - P / Pe)`, Euler's load `Pe`;
//! * far beyond the largest load: a plastic hinge at the foot carries
//!   `P w = Mp (1 - (P / Np)²)`, `w` the whole distance of the top from the
//!   axis. The load falls while the column gives way, so it must be found.
//!
//! The hinge is as long as the column is thick, which theory leaves out.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::nonlinear::run_of;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    compute_nonlinear_on, crooked, hand, Behaviour, Follow, Hardening, HistoryPoint, Nonlinear,
    Stage,
};
use kangal_analysis::structure::{compute_buckling_on, mesh_structure, BucklingCase, Load};
use kangal_analysis::{Action, Hold};
use std::f64::consts::PI;

const LENGTH: f64 = 200.0;
const SIDE: f64 = 10.0;
/// The column is twice as wide, so it buckles one way only.
const WIDTH: f64 = 20.0;
const YIELDING: f64 = 240.0;
const CROOKED: f64 = 1.0;
/// Where the two parts are read: a part of Euler's load, and the distance of
/// the top from the axis.
const EARLY: f64 = 0.4;
const FAR: f64 = 30.0;

fn euler() -> f64 {
    PI * PI * YOUNG * WIDTH * SIDE.powi(3) / 12.0 / (4.0 * LENGTH * LENGTH)
}

/// The load at which the hinge at the foot stands still.
fn hinged() -> f64 {
    let bend = hand::plastic_moment(WIDTH, SIDE, YIELDING);
    let squash = YIELDING * WIDTH * SIDE;
    // P w = Mp (1 - (P / Np)²)
    let b = FAR * squash * squash / bend;
    0.5 * (-b + (b * b + 4.0 * squash * squash).sqrt())
}

pub fn problem() -> Problem {
    Problem {
        id: "column-collapse",
        title: "Column beyond its largest load",
        physics: Physics::Nonlinear,
        about: "A slightly crooked column of an ideally plastic metal pressed until it gives way, and further while its load falls.",
        source: Source::ClosedForm("Euler; plastic hinge with axial force"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("thickness", SIDE, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("yield stress", YIELDING, "MPa"),
            Input::new("crookedness at the top", CROOKED, "mm"),
        ]),
        checks: vec![
            Check::theory("distance of the top, elastic", "mm", CROOKED / (1.0 - EARLY), 0.02),
            Check::theory("load far beyond the peak", "N", hinged(), 0.05),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0, 3.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let column = Part::slab(&rectangle(SIDE, WIDTH), 0.0, LENGTH)?;
    let mut a = Assembly::default();
    a.body("Column", &column, STEEL, size);
    a.hold(Hold::Clamp, vec![on(0, column.start()?)]);
    let load = Load::Faces {
        action: Action::Force(-DVec3::Z * euler()),
        faces: vec![on(0, column.end()?)],
    };
    let loads = [load];
    let meshed = unwatched(|w| mesh_structure(&a.inner, w))?;
    let meshed: Vec<_> = meshed.iter().collect();
    let case = BucklingCase {
        growing: loads.to_vec(),
        standing: Vec::new(),
        motions_stand: false,
        positive: 1,
        negative: 0,
    };
    let modes = unwatched(|w| compute_buckling_on(&a.inner, &meshed, &case, w))?;
    let first =
        (modes.factors.first()).ok_or(VerifyError::NothingToMeasure("the buckled column"))?;
    let mut shape = crooked(first, CROOKED);
    // To the side of growing x.
    if shape.iter().map(|d| d.x).sum::<f64>() < 0.0 {
        shape.iter_mut().for_each(|d| *d = -*d);
    }
    let follow = Follow {
        down_to: 0.02,
        steps: 45,
        largest: 1.0,
    };
    let how = Nonlinear {
        behaviours: vec![Behaviour::Plastic(Hardening::ideal(YIELDING))],
        large: true,
        stages: vec![Stage::all("Pressing", 1, 1.0).following(follow)],
        watched: vec![(0, DVec3::new(0.5 * SIDE, 0.5 * WIDTH, LENGTH))],
        start_shape: shape,
        ..Nonlinear::default()
    };
    let result =
        unwatched(|w| compute_nonlinear_on(&a.inner, &meshed, &loads, &how, w, &mut |_| true))?;
    let away = |h: &HistoryPoint| CROOKED + h.watched[0][0];
    let part = |h: &HistoryPoint| h.loads[0];
    let elastic = between(&result.history, part, EARLY, away);
    let beyond = between(&result.history, away, FAR, part) * euler();
    Ok(run_of(&result, vec![elastic, beyond]))
}

/// `value` where `of` first reaches `at`, between two steps; no number when it
/// never does.
fn between(
    history: &[HistoryPoint],
    of: impl Fn(&HistoryPoint) -> f64,
    at: f64,
    value: impl Fn(&HistoryPoint) -> f64,
) -> f64 {
    let pairs = history.windows(2);
    pairs
        .filter(|w| of(&w[0]) < at && of(&w[1]) >= at)
        .map(|w| {
            let part = (at - of(&w[0])) / (of(&w[1]) - of(&w[0]));
            value(&w[0]) + part * (value(&w[1]) - value(&w[0]))
        })
        .next()
        .unwrap_or(f64::NAN)
}
