// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow of a gas whose density follows its pressure: up to the speed of sound
//! and beyond, with shocks. Mass, momentum and energy are solved together.

mod case;
mod dense;
mod edges;
mod friction;
pub mod hand;
mod jets;
mod marching;
mod outcome;
mod pace;
mod past;
mod point;
mod recall;
mod result;
mod rounds;
mod slopes;
mod start;
mod stirred;
mod sweeps;
mod upwind;
mod warmth;
mod watched;

pub use case::{Comes, ComesBy, Gas, GasCase, GasCondition, GasEntering, Sutherland};
pub use jets::{Fed, Jet, JetSeen};
pub use result::{GasFlow, GasOpening};
pub use warmth::HeatCurve;

use crate::{Flow, FlowError, March, Marched, Mesh, Options, Turbulence, Watch};
use rounds::Solver;

/// Computes the flow of a gas on the fluid cells of `mesh`. Of the options,
/// `relax` has no meaning here.
pub fn solve_gas(
    mesh: &Mesh,
    case: &GasCase,
    options: &Options,
    watch: &mut Watch,
) -> Result<GasFlow, FlowError> {
    check(mesh, case, options)?;
    let mut solver = Solver::new(mesh, case, options.clone())?;
    match options.time {
        None => solver.steady(watch)?,
        Some(time) => solver.in_time(time, watch)?,
    }
    Ok(solver.outcome())
}

/// Follows a gas over time and gathers what `march` asks for; a step that does not settle is
/// made of shorter ones. `told` puts a flow of a gas into the terms the caller counts in, and
/// `moment` gets it at the times that are kept. The steps are all alike.
pub fn march_gas(
    mesh: &Mesh,
    case: &GasCase,
    options: &Options,
    march: &March,
    told: &dyn Fn(GasFlow) -> Flow,
    watch: &mut Watch,
    moment: &mut dyn FnMut(f64, Flow),
) -> Result<Marched, FlowError> {
    check(mesh, case, options)?;
    march.check()?;
    let time = (options.time).ok_or(FlowError::BadInput("the step in time"))?;
    if options.upstream.is_some() {
        return Err(FlowError::BadInput(
            "the part from upstream, of a gas that is pressed together",
        ));
    }
    if march.by_error.is_some() {
        return Err(FlowError::BadInput(
            "steps by their error, of a gas that is pressed together",
        ));
    }
    let mut solver = Solver::new(mesh, case, options.clone())?;
    solver.march(time, march, told, watch, moment)
}

/// Refuses values that make no sense, each with its name.
fn check(mesh: &Mesh, case: &GasCase, options: &Options) -> Result<(), FlowError> {
    if mesh.fluid == 0 {
        return Err(FlowError::Empty);
    }
    let gas = &case.gas;
    let rubs = gas.viscosity > 0.0;
    let mut asked = vec![
        (gas.gas_constant > 0.0, "gas constant"),
        (gas.heat_capacity > gas.gas_constant, "heat capacity"),
        (gas.viscosity >= 0.0, "viscosity"),
        (gas.prandtl > 0.0, "Prandtl number"),
        (
            rubs || case.turbulence == Turbulence::Laminar,
            "viscosity of a turbulent gas",
        ),
    ];
    asked.push((
        !matches!(case.turbulence, Turbulence::Followed(_)),
        "eddies that are followed in a gas that is pressed together",
    ));
    let single = case.turbulence == Turbulence::Stresses;
    asked.push((
        !single && !case.corrections.corners && !case.corrections.warm_layers,
        "single stresses, corners or warm layers of a gas that is pressed together",
    ));
    asked.push((
        case.corrections.onset == crate::Onset::Everywhere,
        "where layers turn turbulent in a gas that is pressed together",
    ));
    if let Turbulence::Tunable(t) = &case.turbulence {
        asked.extend(t.wrong().map(|name| (false, name)));
    }
    if let Some(t) = options.time {
        asked.push((t.step > 0.0, "the step in time"));
    }
    for (_, c) in &case.conditions {
        let (pressure, brings) = match c {
            GasCondition::Wall(_) | GasCondition::Symmetry => continue,
            // The rest of them is looked at place by place.
            GasCondition::TotalBy(_, e) | GasCondition::PressureBy(_, e) => (1.0, e),
            GasCondition::Total(p, _, e)
            | GasCondition::Pressure(p, e)
            | GasCondition::Stream(_, p, e) => (*p, e),
            GasCondition::Quiet(p, part, e) => {
                asked.push((*part >= 0.0, "how far an end that lets waves out holds"));
                (*p, e)
            }
            GasCondition::MassFlow(rate, _, e) | GasCondition::Blows(rate, _, e) => {
                asked.push((*rate > 0.0, "mass flow"));
                (1.0, e)
            }
        };
        asked.push((pressure > 0.0, "absolute pressure"));
        asked.push((brings.temperature > 0.0, "absolute temperature"));
    }
    // Not a number is no usable value either.
    match asked.into_iter().find(|(good, _)| !good) {
        Some((_, name)) => Err(FlowError::BadInput(name)),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "../gas_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../gas_dense_tests.rs"]
mod dense_tests;

#[cfg(test)]
#[path = "../gas_rough_tests.rs"]
mod rough_tests;

#[cfg(test)]
#[path = "../gas_settling_tests.rs"]
mod settling_tests;

#[cfg(test)]
#[path = "../gas_walls_tests.rs"]
mod walls_tests;
