// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plate that makes heat, cooled by a flow in a channel: fluid and solid
//! computed together.
//!
//! The flow repeats along the channel, so heat passes only across it: all heat
//! `q s` of the plate (thickness `s`) goes through the fluid (height `h`) to
//! the cold wall above. The plate is insulated below. Its lower face is then
//! `q s h / kf + q s² / (2 ks)` warmer than the cold wall, its upper face
//! `q s h / kf`.

use crate::flow::{boxed, fluid, run, steady_to, warm, HIGH_Y};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{Block, Case, Fineness, Heat, Place, Solid};

const THICK: f64 = 0.3;
const HIGH: f64 = 0.7;
const VISCOSITY: f64 = 0.02;
const SOLID: f64 = 0.1;
const MADE: f64 = 1.0;

pub fn problem() -> Problem {
    let film = MADE * THICK * HIGH / VISCOSITY;
    Problem {
        id: "cooled-plate",
        title: "Plate cooled by a flow",
        physics: Physics::Flow,
        about: "A plate with heat made evenly inside, under a channel with a cold upper wall; temperatures of its two faces.",
        source: Source::ClosedForm("conduction through two layers"),
        inputs: vec![
            Input::new("thickness of the plate", 1000.0 * THICK, "mm"),
            Input::new("height of the channel", 1000.0 * HIGH, "mm"),
            Input::new("conductivity of the plate", SOLID, "W/(m K)"),
            Input::new("conductivity of the fluid", VISCOSITY, "W/(m K)"),
        ],
        checks: vec![
            Check::exact("upper face", "°C", film, 0.01),
            Check::exact("lower face", "°C", film + MADE * THICK * THICK / (2.0 * SOLID), 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[125.0, 62.5],
            judged_from: 0,
            solve,
        }),
    }
}

/// The face of the plate does not lie on a line of the cells.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let far = 1e3;
    let plate = Block {
        low: DVec3::splat(-far),
        high: DVec3::new(far, THICK, far),
        face: 1,
    };
    let fine = Fineness {
        solid: true,
        ..Fineness::even(h)
    };
    let room = (DVec3::ZERO, DVec3::new(2.0 * h, 1.0, h));
    let mesh = boxed(&plate, room, [true, false, true], &fine)?;
    let mut case = Case::new(fluid(VISCOSITY, 1.0)).with(HIGH_Y, warm(0.0));
    case.drive = DVec3::X * (12.0 * VISCOSITY / (HIGH * HIGH));
    case.heat = Heat::Carried;
    case.solid = Some(Solid {
        density: 1.0,
        conductivity: SOLID,
        heat_capacity: 1.0,
        source: MADE,
    });
    let flow = steady_to(1e-7, &mesh, &case)?;
    let face = (flow.walls.iter())
        .find(|w| matches!(w.place, Place::Wall(_)))
        .ok_or(VerifyError::NothingToMeasure("the plate"))?;
    // From the middle of the lowest cell to the insulated face below it.
    let (lowest, warmest) = (mesh.fluid..mesh.cells())
        .map(|c| (mesh.centre[c].y, flow.temperature[c]))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or(VerifyError::NothingToMeasure("the plate"))?;
    let below = warmest + MADE * lowest * lowest / (2.0 * SOLID);
    Ok(run(&mesh, vec![face.temperature, below]))
}
