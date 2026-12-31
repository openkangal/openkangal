// SPDX-License-Identifier: AGPL-3.0-or-later
//! A beam with a hinge in it (Gerber beam): clamped at one end, held up at
//! the other, a force in the middle of the hung part.
//!
//! The hung part rests on the hinge and on its support with half of the
//! force each. The clamped part is a cantilever with that half at its end:
//! `u = (F / 2) a³ / (3 E I) + 1.2 (F / 2) a / (G A)`. The moment in the
//! hinge is zero.
//!
//! Beam theory lets the held section contract; a clamp on a solid does not,
//! which made this bar of eight heights 1.3 % too stiff. So the first bar is
//! held by a connector to the ground: its end neither moves nor turns in the
//! mean, and is free to contract.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{POISSON, YOUNG};
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::{Connector, Joint, JointKind, Load, Motion};
use kangal_analysis::Action;

const CLAMPED: f64 = 80.0;
const HUNG: f64 = 100.0;
const WIDE: f64 = 8.0;
const HIGH: f64 = 10.0;
const FORCE: f64 = 400.0;

/// The sinking of the hinge.
fn sinking() -> f64 {
    let second = WIDE * HIGH.powi(3) / 12.0;
    let shear = YOUNG / (2.0 * (1.0 + POISSON));
    let half = 0.5 * FORCE;
    half * CLAMPED.powi(3) / (3.0 * YOUNG * second) + 1.2 * half * CLAMPED / (shear * WIDE * HIGH)
}

pub fn problem() -> Problem {
    Problem {
        id: "hinged-beam",
        title: "Beam with a hinge",
        physics: Physics::Static,
        about: "A cantilever, held in the mean of its end, with a second beam hung on its end by a hinge and held up at its other end; a force in the middle of the hung part.",
        source: Source::ClosedForm("statics; Timoshenko's beam"),
        inputs: with_steel(vec![
            Input::new("length of the clamped part", CLAMPED, "mm"),
            Input::new("length of the hung part", HUNG, "mm"),
            Input::new("width", WIDE, "mm"),
            Input::new("height", HIGH, "mm"),
            Input::new("force", FORCE, "N"),
        ]),
        checks: vec![
            Check::exact("force in the hinge", "N", 0.5 * FORCE, 1e-3),
            Check::exact("sinking of the hinge", "mm", sinking(), 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[10.0, 7.0, 5.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    // Both bars stand on their ends: long along z, bent along y.
    let clamped = Part::slab(&rectangle(WIDE, HIGH), 0.0, CLAMPED)?;
    let hung = Part::slab(&rectangle(WIDE, HIGH), CLAMPED, CLAMPED + HUNG)?;
    let mut a = Assembly::default();
    a.body("Clamped", &clamped, STEEL, size);
    a.body("Hung", &hung, STEEL, size);
    let root = Connector {
        motions: [Motion::Held; 6],
        ..Connector::ball([vec![on(0, clamped.start()?)], Vec::new()])
    };
    let hinge = Connector::hinge(
        [vec![on(0, clamped.end()?)], vec![on(1, hung.start()?)]],
        DVec3::X,
    );
    let mut rest = Connector::ball([vec![on(1, hung.end()?)], Vec::new()]);
    // Held up only: along y, the second axis.
    rest.side = Some(DVec3::Y);
    rest.motions[0] = Motion::Free;
    rest.motions[2] = Motion::Free;
    for (name, joint) in [("Hinge", hinge), ("Rest", rest), ("Root", root)] {
        a.inner.joints.push(Joint {
            name: name.into(),
            kind: JointKind::Connector(joint),
        });
    }
    let load = Load::Faces {
        action: Action::Remote {
            force: DVec3::NEG_Y * FORCE,
            moment: DVec3::ZERO,
            at: Some(DVec3::new(0.5 * WIDE, 0.5 * HIGH, CLAMPED + 0.5 * HUNG)),
            follows: false,
        },
        faces: vec![on(1, hung.start()?), on(1, hung.end()?)],
    };
    let (r, f) = a.solve(&[load])?;
    let hinge = &r.fastened.connectors[0];
    let passed: DVec3 = (0..3).map(|k| hinge.force[k] * hinge.axes[k]).sum();
    let end = r.bodies[0]
        .nodes
        .clone()
        .filter(|n| (f.nodes[*n].z - CLAMPED).abs() < 1e-6);
    let sunk: Vec<f64> = end.map(|n| -f.displacement[n].y).collect();
    let mean = sunk.iter().sum::<f64>() / sunk.len().max(1) as f64;
    Ok(f.run(vec![-passed.y, mean]))
}
