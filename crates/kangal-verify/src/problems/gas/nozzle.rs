// SPDX-License-Identifier: AGPL-3.0-or-later
//! A nozzle that narrows and widens, `1 + 2.2 (x - 1.5)²` over its throat, so thin
//! that the gas goes straight through. Without a shock area and speed belong
//! together one by one; with one, what lies behind it follows from the loss of
//! total pressure.

use crate::flow::{HIGH_X, LOW_X};
use crate::gas::{against, along_x, crossing, opening, reservoir, run, steady, K, PLAIN};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::gas::hand;
use kangal_flow::{blocks, GasCase, GasFlow, Mesh};

/// Of the throat, m²; the rest is as long and wide as one likes.
pub(super) const THROAT: f64 = 1e-4;
/// Where the shock stands, over the area of the throat.
const AT: f64 = 3.0;

pub(super) fn area(x: f64) -> f64 {
    1.0 + 2.2 * (x - 1.5).powi(2)
}

/// With the shock at `AT`: the pressure behind the nozzle over that of the
/// reservoir, and the pressures on both sides of the shock.
fn shocked_pressures() -> (f64, [f64; 2]) {
    let before = hand::mach_of_area(K, AT, true).unwrap_or(f64::NAN);
    let Some(s) = hand::shock(K, before) else {
        return (f64::NAN, [f64::NAN; 2]);
    };
    let leaves = hand::mach_of_area(K, area(3.0) * s.rest_pressure, false).unwrap_or(f64::NAN);
    let low = 1.0 / hand::rest_pressure(K, before);
    let behind = s.rest_pressure / hand::rest_pressure(K, leaves);
    (behind, [low, low * s.pressure])
}

fn mass_flow() -> Check {
    let most = THROAT * hand::choked_flow(K, 1.0, 1.0, 1.0);
    Check::exact("mass flow", "kg/s", most, 0.01)
}

fn problem(
    id: &'static str,
    title: &'static str,
    about: &'static str,
    checks: Vec<Check>,
    solve: fn(f64) -> Result<Run, VerifyError>,
) -> Problem {
    Problem {
        id,
        title,
        physics: Physics::Flow,
        about,
        source: Source::ClosedForm("flow of a gas along one line, NACA Report 1135"),
        inputs: vec![
            Input::new("length", 3000.0, "mm"),
            Input::new("ratio of the heat capacities", K, ""),
        ],
        checks,
        status: Status::Solved(Method {
            sizes: &[60.0, 30.0, 15.0],
            judged_from: 1,
            solve,
        }),
    }
}

pub fn free() -> Problem {
    let leaves = hand::mach_of_area(K, area(3.0), true).unwrap_or(f64::NAN);
    problem(
        "nozzle-free",
        "Nozzle that blows into the void",
        "Gas from a reservoir passes a throat and goes on faster than sound.",
        vec![
            mass_flow(),
            Check::exact("speed over that of sound at the end", "", leaves, 0.01),
        ],
        |size| {
            let (mesh, flow) = flow(size, 1e-3)?;
            let leaves = opening(&flow, HIGH_X)?;
            Ok(run(&mesh, vec![-leaves.mass_flow, leaves.mach]))
        },
    )
}

pub fn shocked() -> Problem {
    problem(
        "nozzle-shock",
        "Nozzle with a shock",
        "The pressure behind the nozzle holds a shock where it is three times as wide as its throat.",
        vec![
            mass_flow(),
            Check::exact("place of the shock", "m", 1.5 + ((AT - 1.0) / 2.2f64).sqrt(), 0.01),
        ],
        |size| {
            let (behind, [low, high]) = shocked_pressures();
            let (mesh, flow) = flow(size, behind)?;
            let front = crossing(&along_x(&mesh, &flow.pressure), 0.5 * (low + high))?;
            let leaves = opening(&flow, HIGH_X)?;
            Ok(run(&mesh, vec![-leaves.mass_flow, front]))
        },
    )
}

/// `size`: along the nozzle; it is one cell wide.
fn flow(size: f64, behind: f64) -> Result<(Mesh, GasFlow), VerifyError> {
    let mesh = mesh(size);
    let case = GasCase::new(PLAIN)
        .with(LOW_X, reservoir())
        .with(HIGH_X, against(behind));
    let flow = steady(&mesh, &case, 1e-6, None)?;
    Ok((mesh, flow))
}

pub(super) fn mesh(size: f64) -> Mesh {
    let along = (3000.0 / size).round() as usize;
    let wide = THROAT.sqrt();
    blocks([along, 1, 1], [false; 3], |p| {
        let x = 3.0 * p.x;
        DVec3::new(x, wide * area(x) * (p.y - 0.5), wide * p.z)
    })
}
