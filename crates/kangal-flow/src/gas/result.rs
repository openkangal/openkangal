// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the computed flow of a gas holds.

use super::{Gas, JetSeen};
use crate::read::Judged;
use crate::{Place, Quality, Round, Start, Turbulence, TurbulentFields, WallValue};
use glam::DVec3;

/// Lists by cell follow the cells of the mesh. Velocities are those seen from
/// outside, pressures and temperatures absolute.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GasFlow {
    /// m/s
    pub velocity: Vec<DVec3>,
    /// Pa
    pub pressure: Vec<f64>,
    /// K
    pub temperature: Vec<f64>,
    /// kg/m³
    pub density: Vec<f64>,
    pub turbulence: Option<TurbulentFields>,
    pub walls: Vec<WallValue>,
    /// The holes of a wall jets come out of stand here too.
    pub openings: Vec<GasOpening>,
    /// In the order of the case.
    pub jets: Vec<JetSeen>,
    pub rounds: Vec<Round>,
    /// The residuals fell below the tolerance.
    pub converged: bool,
    /// kg/s that enter less those that leave, over what enters.
    pub mass_error: f64,
    /// Work of the walls that move, into the gas, W.
    pub work: f64,
    /// Heat of the walls, into the gas, W.
    pub heat: f64,
    /// The middle of the place where all that passes reaches the speed of sound, m.
    pub choked: Option<DVec3>,
    /// Energy that enters, work and heat included, less what leaves, W.
    pub energy_error: f64,
}

/// What passes through an opening. Means of totals go by what passes, those of
/// the static values by the area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GasOpening {
    pub place: Place,
    /// m²
    pub area: f64,
    /// Into the region, kg/s.
    pub mass_flow: f64,
    /// Pa
    pub pressure: f64,
    pub total_pressure: f64,
    /// K
    pub temperature: f64,
    pub total_temperature: f64,
    /// Velocity over that of sound.
    pub mach: f64,
    /// Energy carried in, W, counted from absolute zero.
    pub energy: f64,
}

impl GasFlow {
    /// To begin another computation on the same mesh from this flow.
    pub fn as_start(&self) -> Start {
        let turbulent = self.turbulence.as_ref();
        Start {
            velocity: self.velocity.clone(),
            pressure: self.pressure.clone(),
            temperature: self.temperature.clone(),
            k: turbulent.map_or(Vec::new(), |t| t.k.clone()),
            omega: turbulent.map_or(Vec::new(), |t| t.omega.clone()),
            burnt: Vec::new(),
            gases: Vec::new(),
        }
    }

    pub fn opening(&self, place: Place) -> Option<&GasOpening> {
        self.openings.iter().find(|o| o.place == place)
    }

    /// How far it can be trusted. `volume`: that of the cells (`Mesh::volume`).
    pub fn quality(&self, volume: &[f64], turbulence: Turbulence) -> Quality {
        let enters: f64 = self.openings.iter().map(|o| o.energy.max(0.0)).sum();
        let passes = enters + self.work.abs() + self.heat.abs();
        let judged = Judged {
            velocity: &self.velocity,
            walls: &self.walls,
            rounds: &self.rounds,
            converged: self.converged,
            mass_error: self.mass_error,
            heat_error: if passes > 0.0 {
                self.energy_error / passes
            } else {
                0.0
            },
        };
        judged.quality(volume, turbulence)
    }

    /// Velocity over that of sound in a cell.
    pub fn mach(&self, gas: &Gas, cell: usize) -> f64 {
        self.velocity[cell].length() / gas.sound_at(self.pressure[cell], self.temperature[cell])
    }
}
