// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin strip with a central hole, ideally plastic, pulled until it flows
//! across: the pull is the yield stress on the section beside the hole,
//! `s t (W - d)`. Exact for plane stress after Tresca; after von Mises next
//! to the same for this width, and a real plate is not quite in plane stress.
//! An eighth by symmetry.

use super::with_steel;
use crate::geometry::{line, Part};
use crate::nonlinear::{limit_factor, run_of, History};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec2;
use kangal_analysis::structure::nonlinear::{hand, Behaviour, Hardening};
use kangal_analysis::{Action, Hold};
use kangal_kernel::profile::Curve2;

const RADIUS: f64 = 10.0;
const HALF_WIDTH: f64 = 25.0;
const HALF_LENGTH: f64 = 60.0;
const THICKNESS: f64 = 2.0;
const YIELDING: f64 = 240.0;

fn limit() -> f64 {
    hand::holed_plate_limit(2.0 * HALF_WIDTH, 2.0 * RADIUS, THICKNESS, YIELDING)
}

pub fn problem() -> Problem {
    Problem {
        id: "holed-plate-collapse",
        title: "Limit pull of a strip with a hole",
        physics: Physics::Nonlinear,
        about: "An ideally plastic strip with a central hole, pulled along its length until the section beside the hole flows; an eighth with sliders.",
        source: Source::ClosedForm("limit analysis, plane stress"),
        inputs: with_steel(vec![
            Input::new("radius of the hole", RADIUS, "mm"),
            Input::new("half width", HALF_WIDTH, "mm"),
            Input::new("half length", HALF_LENGTH, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("yield stress", YIELDING, "MPa"),
        ]),
        checks: vec![Check::theory("limit pull", "N", limit(), 0.03)],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0, 2.5],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let corners = [
        [RADIUS, 0.0],
        [HALF_LENGTH, 0.0],
        [HALF_LENGTH, HALF_WIDTH],
        [0.0, HALF_WIDTH],
        [0.0, RADIUS],
    ]
    .map(DVec2::from);
    let mut profile: Vec<Curve2> = corners.windows(2).map(|w| line(w[0], w[1])).collect();
    profile.push(Curve2::Arc {
        center: DVec2::ZERO,
        start: corners[0],
        end: corners[4],
    });
    let part = Part::extruded(&profile, 0.5 * THICKNESS)?;
    // The pull over the whole section, as a tension.
    let tension = limit() / (2.0 * HALF_WIDTH * THICKNESS);
    let behaviour = Behaviour::Plastic(Hardening::ideal(YIELDING));
    let result = History::new(&part, size, behaviour)
        .hold(Hold::Slide, &[part.side(0)?, part.side(3)?, part.start()?])
        .load(Action::Pressure(-tension), part.side(1)?)
        .stage("Collapse", 1.2)
        .solve()?;
    Ok(run_of(&result, vec![limit() * limit_factor(&result)]))
}
