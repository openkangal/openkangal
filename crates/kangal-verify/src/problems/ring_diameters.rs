// SPDX-License-Identifier: AGPL-3.0-or-later
//! The modes of a thin ring clamped at its bore, by nodal diameters, on a
//! twelfth of it.
//!
//! A. W. Leissa, Vibration of Plates (NASA SP-160), annular plates clamped
//! inside and free outside, a bore of half the diameter: `w a² sqrt(rho h / D)`
//! is 13.0, 13.3, 14.7 and 18.5 for 0 to 3 nodal diameters, given to three
//! digits. The roots of the exact equation (Bessel functions, nu = 0.3) are
//! 13.024, 13.290, 14.704 and 18.562.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, DENSITY, POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::{compute_wheel_modes_on, mesh_structure, WheelPlan};
use kangal_analysis::Hold;
use std::f64::consts::TAU;

const BORE: f64 = 50.0;
const RADIUS: f64 = 100.0;
const THICKNESS: f64 = 2.0;
const SECTORS: usize = 12;
const DIAMETERS: [usize; 4] = [0, 1, 2, 3];

pub fn problem() -> Problem {
    let bending = YOUNG * THICKNESS.powi(3) / 12.0 / (1.0 - POISSON * POISSON);
    let unit = (bending / (DENSITY * THICKNESS)).sqrt() / (TAU * RADIUS * RADIUS);
    let check = |quantity, factor: f64| Check::theory(quantity, "Hz", factor * unit, 0.02);
    Problem {
        id: "ring-diameters",
        title: "Ring by nodal diameters",
        physics: Physics::Frequency,
        about: "A thin ring clamped at its bore, computed on a twelfth of it.",
        source: Source::ClosedForm("Leissa, Vibration of Plates, annular plates"),
        inputs: with_steel(vec![
            Input::new("radius of the bore", BORE, "mm"),
            Input::new("radius", RADIUS, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            check("frequency without nodal diameter", 13.0),
            check("with one", 13.3),
            check("with two", 14.7),
            check("with three", 18.5),
        ],
        status: Status::Solved(Method {
            sizes: &[8.0, 5.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let sector = ring_sector(BORE, RADIUS, 0.0, TAU / SECTORS as f64);
    let part = Part::extruded(&sector, THICKNESS)?;
    let mut a = Assembly::default();
    a.body("Sector", &part, STEEL, size);
    a.hold(Hold::Clamp, vec![on(0, part.side(3)?)]);
    let plan = WheelPlan {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        sectors: SECTORS,
        low: vec![on(0, part.side(0)?)],
        high: vec![on(0, part.side(2)?)],
        speed: 0.0,
        loads: Vec::new(),
    };
    let (meshed, modes) = unwatched(|w| {
        let meshed = mesh_structure(&a.inner, w)?.swap_remove(0);
        let modes = compute_wheel_modes_on(&a.inner, &meshed, &plan, None, &DIAMETERS, 1, w)?;
        Ok::<_, kangal_analysis::AnalysisError>((meshed, modes))
    })?;
    Ok(Run {
        elements: meshed.elements(),
        nodes: meshed.nodes(),
        values: modes.iter().map(|m| m.frequency).collect(),
    })
}
