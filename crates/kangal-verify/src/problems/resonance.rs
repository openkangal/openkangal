// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cantilever driven at its end with its first frequency.
//!
//! At its frequency a mode answers with `1 / (2 d)` times its part of the
//! deflection at rest. For a force at the end of a cantilever that part is
//! `4 / 1.8751⁴` of `F L³ / (E I)`, against `1 / 3` for all modes together.
//! The other modes are a quarter of a turn behind and do not show.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, DENSITY};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::{mesh_structure, modal_basis_on, Load, Shake};
use kangal_analysis::{Action, Hold};
use kangal_response::{harmonic, never, Curve, Damping, Frame, Quantity};

const LENGTH: f64 = 200.0;
const SIDE: f64 = 10.0;
/// A little more than the other side keeps the two bending directions apart.
const WIDTH: f64 = 11.0;
const DAMPING: f64 = 0.02;

pub fn problem() -> Problem {
    let part = 12.0 / 1.875_104f64.powi(4);
    Problem {
        id: "resonance",
        title: "Cantilever at resonance",
        physics: Physics::Response,
        about:
            "A slender bar clamped at one end, its free end driven across at its first frequency.",
        source: Source::ClosedForm("damped oscillator and the modes of a beam"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("height of the section", SIDE, "mm"),
            Input::new("width of the section", WIDTH, "mm"),
            Input::new("density", DENSITY, "t/mm³"),
            Input::new("damping ratio", DAMPING, ""),
        ]),
        checks: vec![Check::theory(
            "amplitude over the deflection at rest",
            "",
            part / (2.0 * DAMPING),
            0.01,
        )],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let bar = Part::slab(&rectangle(SIDE, WIDTH), 0.0, LENGTH)?;
    let mut a = Assembly::default();
    a.body("Bar", &bar, STEEL, size);
    a.hold(Hold::Clamp, vec![on(0, bar.start()?)]);
    let load = Load::Faces {
        action: Action::Force(DVec3::X * 100.0),
        faces: vec![on(0, bar.end()?)],
    };
    let basis = unwatched(|w| {
        let meshed = mesh_structure(&a.inner, w)?;
        let meshed: Vec<_> = meshed.iter().collect();
        modal_basis_on(&a.inner, &meshed, &[Shake::Loads(vec![load])], 4, None, w)
    })?;
    let no = |_| VerifyError::NothingToMeasure("the response curve");
    let modes = basis.modes(&Damping::of_ratio(DAMPING))?;
    let push = basis.excitation(0, Curve::constant(1.0), Quantity::Displacement, 0.0);
    let first = basis.frequencies[0];
    let run = harmonic(&modes, &[push], &[1e-3 * first, first], &never).map_err(no)?;
    let end = |p: &DVec3| (p.z - LENGTH).abs() < 1e-6;
    let node = basis.shape.nodes.iter().position(end);
    let node = node.ok_or(VerifyError::NothingToMeasure("the end of the bar"))?;
    let curve = run
        .curve(
            &basis.at_node(node, 0),
            Quantity::Displacement,
            Frame::Absolute,
        )
        .map_err(no)?;
    Ok(Run {
        elements: basis.shape.elements,
        nodes: basis.shape.nodes.len(),
        values: vec![curve[1].amplitude() / curve[0].amplitude()],
    })
}
