// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the flow of a gas is computed from. SI units; temperatures are absolute,
//! K, and so are pressures.

use super::{HeatCurve, Jet};
use crate::{Axis, ByPlace, Corrections, Place, Turbulence, Wall};
use glam::DVec3;
use kangal_burn::Cubic;
use std::sync::Arc;

/// A gas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gas {
    /// J/(kg K)
    pub gas_constant: f64,
    /// At constant pressure, J/(kg K).
    pub heat_capacity: f64,
    /// How it follows the temperature; `None`: it stays.
    pub warms: Option<HeatCurve>,
    /// Where it is too dense for p = ρ R T: what the law of its density adds. The heat
    /// capacity is then that of the thin gas.
    pub dense: Option<Cubic>,
    /// Dynamic viscosity, Pa s; zero: without friction, walls slip.
    pub viscosity: f64,
    /// Viscosity times heat capacity over conductivity.
    pub prandtl: f64,
    /// How the viscosity follows the temperature; `None`: it stays.
    pub warming: Option<Sutherland>,
}

/// Sutherland's law for the viscosity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sutherland {
    /// The temperature `Gas::viscosity` is known at, K.
    pub at: f64,
    /// The constant of the gas, K.
    pub constant: f64,
}

impl Gas {
    pub const AIR: Gas = Gas {
        gas_constant: 287.05,
        heat_capacity: 1004.7,
        warms: None,
        dense: None,
        viscosity: 1.716e-5,
        prandtl: 0.71,
        warming: Some(Sutherland {
            at: 273.15,
            constant: 110.4,
        }),
    };

    /// The viscosity from two temperatures, K, at which it is known, Pa s, as tables
    /// of materials give it. `None` when no law of Sutherland passes through both.
    pub fn with_viscosities(self, [a, b]: [(f64, f64); 2]) -> Option<Gas> {
        let ratio = b.1 / a.1 * (a.0 / b.0).powf(1.5);
        let constant = (a.0 - ratio * b.0) / (ratio - 1.0);
        (constant.is_finite() && constant >= 0.0 && a.1 > 0.0).then_some(Gas {
            viscosity: a.1,
            warming: Some(Sutherland { at: a.0, constant }),
            ..self
        })
    }

    pub fn without_friction(self) -> Gas {
        Gas {
            viscosity: 0.0,
            ..self
        }
    }

    /// Of the thin gas, m/s; [`Gas::sound_at`] knows the pressure too.
    pub fn sound(&self, temperature: f64) -> f64 {
        (self.heat_ratio_at(temperature) * self.gas_constant * temperature).sqrt()
    }

    pub fn viscosity_at(&self, temperature: f64) -> f64 {
        match self.warming {
            None => self.viscosity,
            Some(s) => {
                let over = temperature / s.at;
                self.viscosity * over * over.sqrt() * (s.at + s.constant)
                    / (temperature + s.constant)
            }
        }
    }
}

/// What the gas brings with it where it enters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasEntering {
    /// Total temperature: that of the gas brought to rest, K.
    pub temperature: f64,
    /// Velocity fluctuation as a part of the velocity.
    pub turbulence: f64,
    /// Turbulent over molecular viscosity.
    pub viscosity_ratio: f64,
}

impl GasEntering {
    /// With the turbulence of an ordinary duct.
    pub fn at(temperature: f64) -> GasEntering {
        GasEntering {
            temperature,
            turbulence: 0.05,
            viscosity_ratio: 10.0,
        }
    }
}

/// Gas from a reservoir at one place of a boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comes {
    /// Total pressure, Pa.
    pub pressure: f64,
    /// Total temperature, K.
    pub temperature: f64,
    /// The direction it comes in.
    pub along: DVec3,
}

/// [`Comes`] by the place, m.
#[derive(Clone)]
pub struct ComesBy(pub Arc<dyn Fn(DVec3) -> Comes + Send + Sync>);

impl std::fmt::Debug for ComesBy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ComesBy")
    }
}

/// What happens at a boundary. A wall without a condition stands still and lets
/// no heat through, a side without one is a plane of symmetry. Any place can be an
/// opening, faces of the part too: with it the ends of a passage may be curved.
#[derive(Clone, Debug)]
pub enum GasCondition {
    Wall(Wall),
    Symmetry,
    /// Gas from a reservoir of this total pressure, Pa, along a direction or, with
    /// `None`, square to the boundary. Seen from outside, also in a turning case.
    Total(f64, Option<DVec3>, GasEntering),
    /// The same by the place, as an earlier row of blades leaves it. The swirls are those
    /// of the last value, not its temperature.
    TotalBy(ComesBy, GasEntering),
    /// kg/s that enter, spread evenly.
    MassFlow(f64, Option<DVec3>, GasEntering),
    /// kg/(s m²) that a wall blows in square to itself, through many small holes, and how
    /// the wall turns; the total temperature is that seen from the wall.
    Blows(f64, Option<Axis>, GasEntering),
    /// The static pressure the gas leaves against, Pa. Where it leaves faster than
    /// sound the pressure is not felt; what an eddy draws back in comes from rest.
    Pressure(f64, GasEntering),
    /// The same over time, but waves run out through it instead of coming back: the gas is
    /// drawn to the pressure, Pa, only by this part of what a wave across the room would do
    /// (0.25 is usual). In a steady flow it is a `Pressure`.
    Quiet(f64, f64, GasEntering),
    /// The same as `Pressure` with one by the place, Pa.
    PressureBy(ByPlace, GasEntering),
    /// A free stream of this velocity, m/s, static pressure, Pa, and static
    /// temperature: what of it enters follows from the speed of sound.
    Stream(DVec3, f64, GasEntering),
}

/// The flow of a gas to compute.
#[derive(Clone, Debug)]
pub struct GasCase {
    pub gas: Gas,
    /// The last one named for a place holds.
    pub conditions: Vec<(Place, GasCondition)>,
    /// Out of single holes in walls that stay walls.
    pub jets: Vec<Jet>,
    pub turbulence: Turbulence,
    pub corrections: Corrections,
    /// The whole region turns with a rotor and is looked at from it; walls that
    /// turn say so (`Motion::Turning`). Velocities stay those seen from outside.
    pub turning: Option<Axis>,
}

impl GasCase {
    pub fn new(gas: Gas) -> GasCase {
        GasCase {
            gas,
            conditions: Vec::new(),
            jets: Vec::new(),
            turbulence: Turbulence::Laminar,
            corrections: Corrections::default(),
            turning: None,
        }
    }

    pub fn with(mut self, place: Place, condition: GasCondition) -> GasCase {
        self.conditions.push((place, condition));
        self
    }

    pub fn condition(&self, place: Place) -> Option<&GasCondition> {
        (self.conditions.iter().rev())
            .find(|(p, _)| *p == place)
            .map(|(_, c)| c)
    }
}
