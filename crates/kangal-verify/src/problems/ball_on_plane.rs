// SPDX-License-Identifier: AGPL-3.0-or-later
//! A ball pressed on a large block of the same material.
//!
//! Hertz: contact radius `(3 F R / (4 E*))^(1/3)`, largest pressure
//! `3 F / (2 pi a²)`, with `1 / E* = 2 (1 - nu²) / E`. A quarter of both; the
//! elements are small only where the bodies can touch. The error of 5 % is
//! that of a contact circle found node by node with about eight elements over
//! its radius.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{POISSON, YOUNG};
use crate::geometry::{line, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::{DVec2, DVec3};
use kangal_analysis::structure::{FaceJoint, Load, StartGap};
use kangal_analysis::{Action, Hold};
use kangal_kernel::profile::Curve2;
use std::f64::consts::{FRAC_PI_2, PI};

const RADIUS: f64 = 50.0;
const FORCE: f64 = 1000.0;
/// The part of both bodies that is computed, and the zone of small elements.
const SIZE: f64 = 12.0;
const ZONE: f64 = 1.5;

pub fn problem() -> Problem {
    let stiffness = YOUNG / (2.0 * (1.0 - POISSON * POISSON));
    let contact = (3.0 * FORCE * RADIUS / (4.0 * stiffness)).cbrt();
    Problem {
        id: "ball-on-plane",
        title: "Ball on a plane",
        physics: Physics::Nonlinear,
        about: "A ball pressed on a large block of the same material, without friction.",
        source: Source::ClosedForm("Hertz"),
        inputs: with_steel(vec![
            Input::new("radius of the ball", RADIUS, "mm"),
            Input::new("force", FORCE, "N"),
        ]),
        checks: vec![
            Check::theory("radius of the contact", "mm", contact, 0.05),
            Check::theory(
                "largest contact pressure",
                "MPa",
                3.0 * FORCE / (2.0 * PI * contact * contact),
                0.05,
            ),
        ],
        // Element sizes in the contact.
        status: Status::Solved(Method {
            sizes: &[0.2, 0.14, 0.08],
            judged_from: 2,
            solve,
        }),
    }
}

/// The height of the ball above the plane at the distance `r`.
fn height(r: f64) -> f64 {
    RADIUS - (RADIUS * RADIUS - r * r).sqrt()
}

/// The lower cap of the ball; curve 0 is the zone of the contact, 3 the top.
fn cap() -> Vec<Curve2> {
    let at = |r: f64| DVec2::new(r, height(r));
    let arc = |from: f64, to: f64| Curve2::Arc {
        center: DVec2::new(0.0, RADIUS),
        start: at(from),
        end: at(to),
    };
    let (outside, middle) = (DVec2::new(SIZE, SIZE), DVec2::new(0.0, SIZE));
    vec![
        arc(0.0, ZONE),
        arc(ZONE, SIZE),
        line(at(SIZE), outside),
        line(outside, middle),
        line(middle, at(0.0)),
    ]
}

/// The block; curve 4 is the zone of the contact, 0 the bottom.
fn block() -> Vec<Curve2> {
    crate::geometry::polygon(&[
        [0.0, -SIZE],
        [SIZE, -SIZE],
        [SIZE, 0.0],
        [ZONE, 0.0],
        [0.0, 0.0],
    ])
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let ball = Part::turned(&cap(), FRAC_PI_2)?;
    let block = Part::turned(&block(), FRAC_PI_2)?;
    let mut a = Assembly::default();
    a.body("Block", &block, STEEL, 4.0);
    a.body("Ball", &ball, STEEL, 4.0);
    let zones = [block.side(3)?, ball.side(0)?];
    for (b, zone) in zones.into_iter().enumerate() {
        a.inner.bodies[b].mesh.local_sizes.push((zone, size));
    }
    let reach = Some(1.2 * height(ZONE));
    let faces = [on(0, zones[0]), on(1, zones[1])];
    a.join_within(faces, FaceJoint::Touching, StartGap::AsDrawn, reach);
    let mut planes = vec![on(0, block.side(0)?)];
    for (b, part) in [&block, &ball].into_iter().enumerate() {
        planes.extend([part.start()?, part.end()?].map(|f| on(b, f)));
    }
    a.hold(Hold::Slide, planes);
    let push = Load::Faces {
        action: Action::Force(DVec3::Z * (-FORCE / 4.0)),
        faces: vec![on(1, ball.side(3)?)],
    };
    let (r, f) = a.solve(&[push])?;
    let joint = &r.joints[0];
    Ok(f.run(vec![(4.0 * joint.area / PI).sqrt(), joint.pressure]))
}
