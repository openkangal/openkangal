// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin square plate held but free to turn at its edges: sag by Navier's
//! series, lowest frequency and the pressure on two sides at which it buckles
//! (Timoshenko, "Theory of Plates and Shells"). Thin-plate theory leaves out
//! the shear, a part `(t / a)²` of a few units here.
//!
//! All three are closed forms, looked up in open texts: the double series
//! `16 q / (pi⁶ D)` over odd numbers of waves and the frequencies
//! `pi² (m² / a² + n² / b²) sqrt(D / (rho t))` (Wikipedia, "Bending of plates",
//! "Vibration of plates"), and 4 as the smallest coefficient of buckling with
//! all edges held (Hong Kong PolyU, Aerospace Structures of LibreTexts, 11.1).
//! They do not differ between sources.

use super::failed;
use crate::engine::{POISSON, YOUNG};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_shell::cases::plate;
use kangal_shell::grid::Cells;
use kangal_shell::{hand, Layers, Load, Model, Place, Ply, TURN_Z, X, Y};

const SIDE: f64 = 200.0;
const THICKNESS: f64 = 1.0;
const PRESSURE: f64 = 1e-3;
const DENSITY: f64 = 7.85e-9;

pub fn problem() -> Problem {
    let d = hand::plate_stiffness(YOUNG, POISSON, THICKNESS);
    Problem {
        id: "thin-plate",
        title: "Thin square plate",
        physics: Physics::Static,
        about: "A square plate held but free to turn at its edges: pressed, vibrating, buckling.",
        source: Source::ClosedForm("Navier's series"),
        inputs: super::super::with_steel(vec![
            Input::new("side", SIDE, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("pressure", PRESSURE, "MPa"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::theory("sag", "mm", hand::plate_sag(SIDE, SIDE, d, PRESSURE), 0.01),
            Check::theory(
                "lowest frequency",
                "Hz",
                hand::plate_frequency([SIDE; 2], [1, 1], d, THICKNESS * DENSITY),
                0.01,
            ),
            Check::theory(
                "force per length at buckling",
                "N/mm",
                hand::plate_buckling(SIDE, d),
                0.01,
            ),
        ],
        status: Status::Solved(Method {
            sizes: &[25.0, 12.5, 6.25],
            judged_from: 1,
            solve,
        }),
    }
}

/// Two opposite sides pressed by 1 N/mm each.
fn squeeze(m: &Model, n: usize) -> Vec<Load> {
    let on = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let sides = m.points.iter().enumerate().filter_map(|(p, x)| {
        let way = if on(x.x, 0.0) {
            1.0
        } else if on(x.x, SIDE) {
            -1.0
        } else {
            return None;
        };
        let end = on(x.y, 0.0) || on(x.y, SIDE);
        let share = SIDE / n as f64 * if end { 0.5 } else { 1.0 };
        Some(Load::Force {
            place: Place::Point(p as u32),
            force: DVec3::X * (way * share),
            moment: DVec3::ZERO,
        })
    });
    sides.collect()
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let n = (SIDE / size).round() as usize;
    let layers = Layers::even(THICKNESS, Ply::even(YOUNG, POISSON, DENSITY));
    let free = plate(n, Cells::Quads, layers, 0.2).map_err(failed)?;
    let centre = ((n + 1) * (n / 2) + n / 2) as u32;

    let mut flat = free.clone();
    flat.hold_where(|_| true, &[X, Y, TURN_Z]);
    let loads = (0..flat.shells.len()).map(|shell| Load::Pressure {
        shell,
        pressure: PRESSURE,
    });
    let rest = flat.rest(&[loads.collect()], &|| false).map_err(failed)?;
    let sag = rest[0].at(Place::Point(centre)).map_err(failed)?[0].z.abs();
    let lowest = flat.vibrate(1, &|| false).map_err(failed)?;

    let mut pressed = free;
    let loads = squeeze(&pressed, n);
    pressed.hold(centre, &[X, Y]);
    pressed.hold(centre + 1, &[Y]);
    let buckled = pressed.buckle(&loads, 1, &|| false).map_err(failed)?;
    let (Some(mode), Some(buckles)) = (lowest.modes.first(), buckled.modes.first()) else {
        return Err(VerifyError::NothingToMeasure("the lowest mode"));
    };
    Ok(Run {
        elements: flat.shells.len(),
        nodes: flat.points.len(),
        values: vec![sag, mode.frequency, buckles.factor],
    })
}
