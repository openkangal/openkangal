// SPDX-License-Identifier: AGPL-3.0-or-later
//! The end of a bar is suddenly moved with an even speed: a front runs into
//! it with `c = sqrt(E / rho)`, and behind it the stress is `rho c v`. The
//! material does not contract, so the bar has one dimension.

use super::with_steel;
use crate::engine::{DENSITY, YOUNG};
use crate::impact::{balance, bar, follow, measured, passes};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_fe::nonlinear::Law;
use kangal_impact::{hand, Body, Hold, NodeRef, Settings, Study};
use kangal_response::Curve;

const LENGTH: f64 = 100.0;
const SIDE: f64 = 4.0;
/// mm/s.
const SPEED: f64 = 1000.0;

pub fn problem() -> Problem {
    let c = hand::bar_wave(YOUNG, DENSITY);
    Problem {
        id: "bar-wave",
        title: "Wave in a bar",
        physics: Physics::Impact,
        about: "The end of a bar is suddenly moved: speed and stress of the front.",
        source: Source::ClosedForm("wave along a slender bar"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("speed of the end", SPEED, "mm/s"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::exact("time to the middle", "s", 0.5 * LENGTH / c, 0.02),
            Check::exact(
                "stress behind the front",
                "MPa",
                hand::wave_stress(YOUNG, DENSITY, SPEED),
                0.02,
            ),
            Check::theory("energy found over that brought in", "", 1.0, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0, 1.0, 0.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let mesh = bar(0.0, LENGTH, SIDE, size);
    let ends = mesh.node_sets["x0"].clone();
    let middle = |x: &[f64; 3]| (x[0] - 0.5 * LENGTH).abs() < 1e-6;
    let node = mesh.nodes.iter().position(middle);
    let node = node.ok_or(VerifyError::NothingToMeasure("the middle"))? as u32;
    let law = Law::Elastic {
        young: YOUNG,
        poisson: 0.0,
    };
    let end = 0.9 * LENGTH / hand::bar_wave(YOUNG, DENSITY);
    let mut settings = Settings::until(end);
    settings.samples = 1000;
    let mut study = Study::new(vec![Body::new("Bar", mesh, law, DENSITY)], settings);
    study.curves.push(Curve::constant(SPEED));
    study.watched.push(NodeRef { body: 0, node });
    study.holds.extend(ends.into_iter().map(|node| Hold {
        body: 0,
        node,
        direction: [1.0, 0.0, 0.0],
        speed: Some(0),
    }));
    let out = follow(&study)?;
    let last = &out.frames[out.frames.len() - 1].bodies[0];
    let values = vec![
        passes(&out, 0.5 * SPEED, |h| h.watched[0][1][0]),
        -last.stress[node as usize][0],
        balance(&out),
    ];
    Ok(measured(&study, values))
}
