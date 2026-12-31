// SPDX-License-Identifier: AGPL-3.0-or-later
//! A simple turbojet at rest: one radial compressor stage, a combustor, one
//! axial turbine stage and a converging nozzle, on one shaft.
//!
//! The cycle is that of Saravanamuttoo, Rogers, Cohen, *Gas Turbine
//! Theory*, chapters 2 and 3; the efficiencies of the two stages are taken
//! from their own mean-line estimates until both agree.

use super::{axial_turbine, compressor, positive, Gas, SizingError, Total};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Duty {
    pub ambient: Total,
    pub mass_flow: f64,
    pub pressure_ratio: f64,
    pub turbine_inlet: f64,
    /// Outer diameter of the compressor wheel.
    pub diameter: f64,
    /// Outer diameter of the turbine wheel.
    pub turbine_diameter: f64,
}

/// What the parts besides the two stages lose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub mechanical: f64,
    pub combustion: f64,
    /// Pressure lost in the combustor, as a part of its inlet pressure.
    pub combustor_pressure: f64,
    pub nozzle: f64,
    /// Lower heating value of the fuel, J/kg.
    pub fuel: f64,
}

impl Default for Parts {
    fn default() -> Parts {
        Parts {
            mechanical: 0.97,
            combustion: 0.93,
            combustor_pressure: 0.06,
            nozzle: 0.95,
            fuel: 43e6,
        }
    }
}

/// The states along the engine and what it gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cycle {
    pub compressor_outlet: Total,
    pub turbine_inlet: Total,
    pub turbine_outlet: Total,
    /// Work of the compressor, J/kg of air.
    pub compressor_work: f64,
    /// Work of the turbine, J/kg of gas.
    pub turbine_work: f64,
    pub fuel_ratio: f64,
    pub jet_speed: f64,
    /// N; at rest the thrust is the momentum of the jet, and of its
    /// pressure when the nozzle is choked.
    pub thrust: f64,
    pub nozzle_area: f64,
}

/// The cycle for given efficiencies of the stages.
pub fn cycle(
    duty: &Duty,
    parts: &Parts,
    compressor: f64,
    turbine: f64,
) -> Result<Cycle, SizingError> {
    let (air, hot) = (Gas::AIR, Gas::COMBUSTION);
    let ideal = duty.pressure_ratio.powf(air.exponent()) - 1.0;
    let compressor_work = air.cp * duty.ambient.t * ideal / compressor;
    let outlet = Total {
        t: duty.ambient.t + compressor_work / air.cp,
        p: duty.ambient.p * duty.pressure_ratio,
    };
    if duty.turbine_inlet <= outlet.t {
        return Err(SizingError::BadInput("turbine inlet temperature"));
    }
    let fuel_ratio = hot.cp * (duty.turbine_inlet - outlet.t) / (parts.combustion * parts.fuel);
    let turbine_inlet = Total {
        t: duty.turbine_inlet,
        p: outlet.p * (1.0 - parts.combustor_pressure),
    };
    let turbine_work = compressor_work / (parts.mechanical * (1.0 + fuel_ratio));
    let left = 1.0 - turbine_work / (hot.cp * turbine_inlet.t * turbine);
    if left <= 0.05 {
        return Err(SizingError::NoWork);
    }
    let turbine_outlet = Total {
        t: turbine_inlet.t - turbine_work / hot.cp,
        p: turbine_inlet.p * left.powf(1.0 / hot.exponent()),
    };
    if turbine_outlet.p <= duty.ambient.p {
        return Err(SizingError::NoWork);
    }
    let flow = duty.mass_flow * (1.0 + fuel_ratio);
    // The nozzle: down to the ambient pressure, or to sonic speed.
    let critical =
        (1.0 - (hot.gamma - 1.0) / (hot.gamma + 1.0) / parts.nozzle).powf(1.0 / hot.exponent());
    let p = duty.ambient.p.max(turbine_outlet.p * critical);
    let drop = parts.nozzle * (1.0 - (p / turbine_outlet.p).powf(hot.exponent()));
    let t = turbine_outlet.t * (1.0 - drop);
    let jet_speed = (2.0 * hot.cp * turbine_outlet.t * drop).sqrt();
    let nozzle_area = flow * hot.r() * t / (p * jet_speed);
    Ok(Cycle {
        compressor_outlet: outlet,
        turbine_inlet,
        turbine_outlet,
        compressor_work,
        turbine_work,
        fuel_ratio,
        jet_speed,
        thrust: flow * jet_speed + (p - duty.ambient.p) * nozzle_area,
        nozzle_area,
    })
}

/// The engine: its cycle and both stages, sized for each other.
#[derive(Clone, Debug)]
pub struct Engine {
    pub cycle: Cycle,
    pub compressor: compressor::Compressor,
    pub turbine: axial_turbine::AxialTurbine,
    /// Diameter of the nozzle without a cone in it.
    pub nozzle_diameter: f64,
}

pub fn design(
    duty: &Duty,
    parts: &Parts,
    wheel: &compressor::Choice,
    stage: &axial_turbine::Choice,
) -> Result<Engine, SizingError> {
    positive(duty.diameter, "diameter")?;
    let compressor = compressor::design(
        &compressor::Duty {
            gas: Gas::AIR,
            inlet: duty.ambient,
            mass_flow: duty.mass_flow,
            pressure_ratio: duty.pressure_ratio,
            speed: None,
            diameter: Some(duty.diameter),
        },
        wheel,
    )?;
    let mut efficiency = 0.8;
    for _ in 0..40 {
        let c = cycle(duty, parts, compressor.efficiency, efficiency)?;
        let turbine = axial_turbine::design(
            &axial_turbine::Duty {
                gas: Gas::COMBUSTION,
                inlet: c.turbine_inlet,
                mass_flow: duty.mass_flow * (1.0 + c.fuel_ratio),
                work: c.turbine_work,
                speed: compressor.speed,
                tip_diameter: Some(duty.turbine_diameter),
            },
            stage,
        )?;
        if (turbine.efficiency - efficiency).abs() < 1e-9 {
            return Ok(Engine {
                cycle: c,
                compressor,
                turbine,
                nozzle_diameter: (4.0 * c.nozzle_area / PI).sqrt(),
            });
        }
        efficiency = turbine.efficiency;
    }
    Err(SizingError::NoWork)
}
