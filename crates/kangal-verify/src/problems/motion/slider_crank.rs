// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drive of a piston. With `r sin(a) = -l sin(b)` the way of the slider
//! is `r cos(a) + l cos(b)`; its derivatives and those of the middle of the
//! rod give the power that changes the energy of the motion, and with the
//! even speed the torque (any book on engines; `kangal_motion::hand`).

use super::*;
use crate::{Check, Input, Physics, Source};
use kangal_motion::hand::SliderCrank;
use std::f64::consts::FRAC_PI_4;

const ENGINE: SliderCrank = SliderCrank {
    crank: 40.0,
    rod: 140.0,
    speed: 300.0,
    slider_mass: 5e-4,
    rod_mass: 7e-4,
    rod_inertia: 1.2,
};

pub fn problem() -> Problem {
    let e = &ENGINE;
    Problem {
        id: "slider-crank",
        title: "Slider and crank",
        physics: Physics::Motion,
        about: "A crank turns evenly and drives a slider through a rod; seen an eighth of a turn past the far dead point.",
        source: Source::ClosedForm("kinematics of the slider-crank and its energy"),
        inputs: vec![
            Input::new("crank", e.crank, "mm"),
            Input::new("rod", e.rod, "mm"),
            Input::new("speed", e.speed, "rad/s"),
            Input::new("mass of the slider", e.slider_mass, "t"),
            Input::new("mass of the rod", e.rod_mass, "t"),
            Input::new("inertia of the rod about its middle", e.rod_inertia, "t·mm²"),
        ],
        checks: vec![
            Check::theory(
                "acceleration of the slider",
                "mm/s²",
                e.slider_acceleration(FRAC_PI_4),
                1e-6,
            ),
            Check::theory("torque of the crank", "N·mm", e.torque(FRAC_PI_4), 1e-6),
        ],
        status: driven(solve),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let e = &ENGINE;
    let pin = DVec3::X * e.crank;
    let end = DVec3::X * (e.crank + e.rod);
    let rod = DMat3::from_diagonal(DVec3::new(1e-2, 1.0, 1.0) * e.rod_inertia);
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Crank", 1e-3, DVec3::ZERO, pin),
            Body::new("Rod", e.rod_mass, 0.5 * (pin + end), rod),
            lump("Slider", e.slider_mass, end),
        ],
        joints: vec![
            hinge("Main bearing", [0, 1], DVec3::ZERO),
            hinge("Crank pin", [1, 2], pin),
            hinge("Piston pin", [2, 3], end),
            Joint::new("Guide", JointKind::Prismatic, [0, 3], end, DVec3::X),
        ],
        drives: crank(e.speed),
        ..Model::default()
    };
    let out = follow(&model, FRAC_PI_4 / e.speed, 5, size)?;
    let m = last(&out);
    let values = vec![m.accelerations[3].along.x, m.drives[0].effort];
    Ok(measured(&model, &out, values))
}
