// SPDX-License-Identifier: AGPL-3.0-or-later
//! Carbon dioxide of 100 bar through the nozzle of `nozzle.rs`: so dense that 14 % more passes
//! than a thin gas would let through. The known number follows from energy and entropy along one
//! line by the same cubic law, found by a computation of its own in steps of a ten-thousandth of
//! the pressure.

use super::nozzle::{mesh, THROAT};
use crate::flow::{HIGH_X, LOW_X};
use crate::gas::{opening, run, steady};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_burn::{Cubic, CARBON_DIOXIDE};
use kangal_flow::{Gas, GasCase, GasCondition, GasEntering};

/// Pa and K, at rest in front.
const PRESSURE: f64 = 1e7;
const WARM: f64 = 400.0;
/// J/(kg K), of the thin gas.
const HOLDS: f64 = 850.0;
/// kg/(s m²).
const MOST: f64 = 27_579.86;

pub fn problem() -> Problem {
    Problem {
        id: "nozzle-dense",
        title: "Nozzle for a gas under pressure",
        physics: Physics::Flow,
        about:
            "Carbon dioxide of 100 bar passes a throat at the speed of sound; the law of a thin \
                gas would tell 12 % too little.",
        source: Source::ClosedForm(
            "energy and entropy along one line by the cubic law of Peng and Robinson",
        ),
        inputs: vec![
            Input::new("length", 3000.0, "mm"),
            Input::new("total pressure", 1e-5 * PRESSURE, "bar"),
            Input::new("total temperature", WARM, "K"),
        ],
        checks: vec![Check::exact("mass flow", "kg/s", THROAT * MOST, 0.01)],
        status: Status::Solved(Method {
            sizes: &[60.0, 30.0, 15.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let [t, p, w, r] = CARBON_DIOXIDE;
    let gas = Gas {
        gas_constant: r,
        heat_capacity: HOLDS,
        dense: Cubic::new(r, t, p, w),
        ..Gas::AIR
    };
    let mesh = mesh(size);
    let enters = GasEntering::at(WARM);
    let case = GasCase::new(gas.without_friction())
        .with(LOW_X, GasCondition::Total(PRESSURE, None, enters))
        // Low enough for the speed of sound, high enough to stay a gas.
        .with(HIGH_X, GasCondition::Pressure(0.5 * PRESSURE, enters));
    let flow = steady(&mesh, &case, 1e-6, None)?;
    Ok(run(&mesh, vec![-opening(&flow, HIGH_X)?.mass_flow]))
}
