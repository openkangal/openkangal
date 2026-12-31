// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burnt gas through the nozzle of `nozzle.rs`: its heat capacity falls as it cools
//! down on the way, so that no formula with one ratio of heat capacities holds. Along
//! one line, without losses, energy and entropy stay: from them follow the flow and the
//! end, looked for in small steps.

use super::nozzle::{area, mesh, THROAT};
use crate::flow::{HIGH_X, LOW_X};
use crate::gas::{opening, run, steady};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_burn::{flame_complete, Feed, Fuel};
use kangal_flow::{Gas, GasCase, GasCondition, GasEntering};

/// Pa and K, at rest in front.
const PRESSURE: f64 = 4e5;
const WARM: f64 = 1400.0;
/// Air given over the air needed.
const AIR: f64 = 3.0;
const STEPS: u32 = 20_000;

fn burnt() -> Option<Gas> {
    let burnt = flame_complete(&Feed::new(Fuel::Kerosene, AIR), PRESSURE).ok()?;
    Some(Gas::of_mixture(&burnt.mixture)?.without_friction())
}

/// kg/(s m²) and the speed where the gas has cooled to `t`.
fn at(gas: &Gas, t: f64) -> [f64; 2] {
    let speed = (2.0 * (gas.enthalpy(WARM) - gas.enthalpy(t)))
        .max(0.0)
        .sqrt();
    let density = PRESSURE * gas.pressed_by(WARM, t) / (gas.gas_constant * t);
    [density * speed, speed]
}

/// The most that passes a square metre, and the speed over that of sound at the end.
fn known() -> [f64; 2] {
    let Some(gas) = burnt() else {
        return [f64::NAN; 2];
    };
    let temperature = |i: u32| WARM * (1.0 - 0.8 * f64::from(i) / f64::from(STEPS));
    let most = (0..STEPS)
        .map(|i| at(&gas, temperature(i))[0])
        .fold(0.0, f64::max);
    let goal = most / area(3.0);
    // From the cold side: faster than sound.
    let end = (0..STEPS).rev().map(temperature);
    let end = end.into_iter().find(|t| at(&gas, *t)[0] >= goal);
    let mach = end.map_or(f64::NAN, |t| at(&gas, t)[1] / gas.sound(t));
    [most, mach]
}

pub fn problem() -> Problem {
    let [most, mach] = known();
    Problem {
        id: "nozzle-burnt",
        title: "Nozzle for burnt gas",
        physics: Physics::Flow,
        about: "Burnt kerosene with three times the air it needs passes a throat; its heat \
                capacity falls on the way.",
        source: Source::ClosedForm(
            "energy and entropy along one line, heat capacities of NASA TM-4513",
        ),
        inputs: vec![
            Input::new("length", 3000.0, "mm"),
            Input::new("total pressure", 1e-5 * PRESSURE, "bar"),
            Input::new("total temperature", WARM, "K"),
            Input::new("air over the air needed", AIR, ""),
        ],
        checks: vec![
            Check::exact("mass flow", "kg/s", THROAT * most, 0.01),
            Check::exact("speed over that of sound at the end", "", mach, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[60.0, 30.0, 15.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let gas = burnt().ok_or(VerifyError::NothingToMeasure("the burnt gas"))?;
    let mesh = mesh(size);
    let enters = GasEntering::at(WARM);
    let case = GasCase::new(gas)
        .with(LOW_X, GasCondition::Total(PRESSURE, None, enters))
        .with(HIGH_X, GasCondition::Pressure(1e-3 * PRESSURE, enters));
    let flow = steady(&mesh, &case, 1e-6, None)?;
    let leaves = opening(&flow, HIGH_X)?;
    Ok(run(&mesh, vec![-leaves.mass_flow, leaves.mach]))
}
