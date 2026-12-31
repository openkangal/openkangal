// SPDX-License-Identifier: AGPL-3.0-or-later
//! The only calls of the solver for gases. Its problems are stated with a gas
//! constant, a pressure and a temperature of one, so that the speed of sound in the
//! gas at rest is the root of the ratio of the heat capacities, 1.4.

use crate::{Run, VerifyError};
use kangal_flow::{
    solve_gas, Gas, GasCase, GasCondition, GasEntering, GasFlow, Mesh, Options, Place, Start, Watch,
};

pub(crate) const K: f64 = 1.4;

/// The gas of the problems, without friction.
pub(crate) const PLAIN: Gas = Gas {
    gas_constant: 1.0,
    heat_capacity: 3.5,
    warms: None,
    dense: None,
    viscosity: 0.0,
    prandtl: 0.72,
    warming: None,
};

/// From a reservoir of pressure and temperature one.
pub(crate) fn reservoir() -> GasCondition {
    GasCondition::Total(1.0, None, GasEntering::at(1.0))
}

pub(crate) fn against(pressure: f64) -> GasCondition {
    GasCondition::Pressure(pressure, GasEntering::at(1.0))
}

/// Gas at rest at pressure and temperature one, for a room without openings.
pub(crate) fn at_rest(mesh: &Mesh) -> Start {
    Start {
        pressure: vec![1.0; mesh.fluid],
        temperature: vec![1.0; mesh.fluid],
        ..Start::default()
    }
}

/// The steady flow; one that does not settle is a failure.
pub(crate) fn steady(
    mesh: &Mesh,
    case: &GasCase,
    tolerance: f64,
    start: Option<Start>,
) -> Result<GasFlow, VerifyError> {
    let options = Options {
        rounds: 10_000,
        tolerance,
        start,
        ..Options::default()
    };
    let flow = compute(mesh, case, &options)?;
    if flow.converged {
        Ok(flow)
    } else {
        Err(VerifyError::NothingToMeasure("a steady flow"))
    }
}

pub(crate) fn compute(
    mesh: &Mesh,
    case: &GasCase,
    options: &Options,
) -> Result<GasFlow, VerifyError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    Ok(solve_gas(mesh, case, options, &mut watch)?)
}

pub(crate) fn run(mesh: &Mesh, values: Vec<f64>) -> Run {
    crate::flow::run(mesh, values)
}

/// Where the values of a row, sorted by place, pass a level on their way up or down
/// for the last time.
pub(crate) fn crossing(row: &[(f64, f64)], level: f64) -> Result<f64, VerifyError> {
    (row.windows(2).rev())
        .find(|w| (w[0].1 > level) != (w[1].1 > level))
        .map(|w| w[0].0 + (w[1].0 - w[0].0) * (level - w[0].1) / (w[1].1 - w[0].1))
        .ok_or(VerifyError::NothingToMeasure("the shock"))
}

/// A value of the flow by the place along x.
pub(crate) fn along_x(mesh: &Mesh, values: &[f64]) -> Vec<(f64, f64)> {
    let mut row: Vec<(f64, f64)> = (mesh.centre.iter().zip(values))
        .map(|(c, v)| (c.x, *v))
        .collect();
    row.sort_by(|a, b| a.0.total_cmp(&b.0));
    row
}

pub(crate) fn opening(
    flow: &GasFlow,
    place: Place,
) -> Result<&kangal_flow::GasOpening, VerifyError> {
    (flow.opening(place)).ok_or(VerifyError::NothingToMeasure("an opening"))
}
