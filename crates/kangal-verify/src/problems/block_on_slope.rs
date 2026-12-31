// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block on a slope with friction (Coulomb).
//!
//! It rests while the tangent of the slope is below the number of the
//! friction; the friction is then the tangent times the pressing force. On a
//! steeper slope it slides off, which the program refuses to compute.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::{FaceJoint, Load, StartGap};
use kangal_analysis::{AnalysisError, Hold};

const FRICTION: f64 = 0.3;
/// How near to the limit the slopes come, as a part of it.
const NEAR: f64 = 0.05;
const SIDE: f64 = 24.0;
const THICK: f64 = 6.0;

pub fn problem() -> Problem {
    Problem {
        id: "block-on-slope",
        title: "Block on a slope",
        physics: Physics::Nonlinear,
        about: "A flat block under its weight on a slope, with friction: 5 % below and 5 % above the slope at which it slides.",
        source: Source::ClosedForm("Coulomb friction"),
        inputs: with_steel(vec![
            Input::new("friction", FRICTION, ""),
            Input::new("side of the block", SIDE, "mm"),
            Input::new("thickness of the block", THICK, "mm"),
        ]),
        checks: vec![
            Check::exact("friction over pressing force, resting", "", FRICTION * (1.0 - NEAR), 1e-3),
            Check::zero("steeper slopes on which it rests", 1e-9),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let slope = Part::slab(&rectangle(SIDE, SIDE), -THICK, 0.0)?;
    let block = Part::extruded(&rectangle(SIDE, SIDE), THICK)?;
    let mut a = Assembly::default();
    a.body("Block", &block, STEEL, size);
    a.body("Slope", &slope, STEEL, 1.4 * size);
    let faces = [on(0, block.start()?), on(1, slope.end()?)];
    a.join(faces, FaceJoint::Friction(FRICTION), StartGap::Closed);
    a.hold(Hold::Clamp, vec![on(1, slope.start()?)]);
    let weight = |tangent: f64| Load::Gravity {
        pull: DVec3::new(tangent, 0.0, -1.0).normalize() * 9810.0,
    };
    let (r, f) = a.solve(&[weight(FRICTION * (1.0 - NEAR))])?;
    let force = r.joints[0].force;
    let rests = match a.solve(&[weight(FRICTION * (1.0 + NEAR))]) {
        Ok(_) => 1.0,
        Err(VerifyError::Analysis(AnalysisError::Condition(_))) => 0.0,
        Err(e) => return Err(e),
    };
    Ok(f.run(vec![force.x.hypot(force.y) / force.z.abs(), rests]))
}
