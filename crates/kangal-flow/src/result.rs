// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computed flow holds: values in the cells, at the walls and at the
//! openings.

use crate::{Burnt, DiscSeen, Place, Round, Shone, Start, GASES};
use glam::DVec3;

/// A computed flow. Lists by cell follow the cells of the mesh; those of the
/// fluid come first and are the only ones with velocity and pressure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    /// m/s
    pub velocity: Vec<DVec3>,
    /// Pa; without the weight of the fluid itself.
    pub pressure: Vec<f64>,
    /// In all cells, solid ones too; empty without heat.
    pub temperature: Vec<f64>,
    /// Amount carried, or the part that came with the fuel; empty when nothing is.
    pub substance: Vec<f64>,
    /// The part of the mass that is each of the gases of the case, by cell; empty without.
    pub gases: Vec<Vec<f64>>,
    /// Of the gases: what was cut off beyond none and all, over all of them, when it counts.
    pub clipped: Option<f64>,
    /// How long ago the fluid in each cell came in, s; empty when not asked for.
    pub age: Vec<f64>,
    /// The vapour that settles on each wall, kg/s; those with none are left out.
    pub dew: Vec<(Place, f64)>,
    pub turbulence: Option<TurbulentFields>,
    /// Where the large eddies are followed: energy of those too small for the cells, m²/s²;
    /// empty otherwise.
    pub unseen: Vec<f64>,
    pub burnt: Option<Burnt>,
    /// Of the gases that burn, to begin another flow from.
    pub burnt_start: Vec<[f64; 3]>,
    /// In the order of the case.
    pub discs: Vec<DiscSeen>,
    pub walls: Vec<WallValue>,
    pub openings: Vec<OpeningValue>,
    pub rounds: Vec<Round>,
    /// The residuals fell below the tolerance. Otherwise the values are those
    /// of the last round, and how far off is in `rounds`.
    pub converged: bool,
    /// Volume that enters less volume that leaves, over what enters; of a gas that burns
    /// the mass.
    pub mass_error: f64,
    /// Heat that enters less heat that leaves, W.
    pub heat_error: f64,
    /// Of a slow gas that swells in a closed room: its pressure over that it had at the
    /// temperature of the case.
    pub pressed: Option<f64>,
    /// Of a gas: the middle of the place where all that passes reaches the speed of sound.
    pub choked: Option<DVec3>,
    /// What the walls shone at each other.
    pub shone: Option<Shone>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurbulentFields {
    /// Energy of the fluctuations, m²/s².
    pub k: Vec<f64>,
    /// How fast it dies away, 1/s.
    pub omega: Vec<f64>,
    /// Added viscosity, Pa s.
    pub viscosity: Vec<f64>,
    /// The stresses over the density, m²/s², by xx, yy, zz, xy, xz, yz; empty unless each has
    /// an equation of its own.
    pub stresses: Vec<[f64; 6]>,
    /// The part of the time each cell is turbulent; empty unless it was asked where layers
    /// turn so.
    pub share: Vec<f64>,
    /// The part of the room where swirl or bent walls would change what is made of the
    /// fluctuations by more than a fifth. Zero where they are taken in.
    pub bent: f64,
}

/// The values on the piece of a wall that belongs to one cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallValue {
    pub place: Place,
    pub cell: u32,
    pub centre: DVec3,
    /// Out of the fluid, as long as the area.
    pub area: DVec3,
    /// Pa
    pub pressure: f64,
    /// The pull of the fluid along the wall, Pa.
    pub shear: DVec3,
    /// Of the wall; `NAN` without heat.
    pub temperature: f64,
    /// Of the fluid beside it, one cell away; `NAN` without heat.
    pub fluid_temperature: f64,
    /// Exchange between the two, W/(m² K): `heat` is this times their
    /// difference. Known also where no heat passes.
    pub film: f64,
    /// From the wall into the fluid, W/m².
    pub heat: f64,
    /// What light brings into the wall, less what the wall gives off, W/m²: from other
    /// walls, openings, the gas and the sun.
    pub shine: f64,
    /// Distance of the first cell in wall units.
    pub y_plus: f64,
}

/// What passes through an opening or an open side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpeningValue {
    pub place: Place,
    /// m²
    pub area: f64,
    /// Into the region, m³/s; of a gas that burns as it is at the opening.
    pub volume_flow: f64,
    /// The same, kg/s.
    pub mass_flow: f64,
    /// Mean over the area, Pa.
    pub pressure: f64,
    /// Pressure with that of the motion, mean over what passes, Pa.
    pub total_pressure: f64,
    /// Mean over what passes; `NAN` without heat.
    pub temperature: f64,
    /// Heat carried in, W, counted from temperature 0; of a gas that burns with the heat
    /// of formation.
    pub heat: f64,
    /// Of the carried substance: the mean over what passes, and how far it is off
    /// that on the average (root of the mean square); zero without.
    pub substance: [f64; 2],
    /// Of each gas and of the age, s, the mean over what passes; zero without.
    pub gases: [f64; GASES],
    pub age: f64,
}

impl Flow {
    /// To begin another computation on the same mesh from this flow, after a
    /// small change of the conditions.
    pub fn as_start(&self) -> Start {
        let turbulent = self.turbulence.as_ref();
        Start {
            velocity: self.velocity.clone(),
            pressure: self.pressure.clone(),
            temperature: self.temperature.clone(),
            k: turbulent.map_or(Vec::new(), |t| t.k.clone()),
            omega: turbulent.map_or(Vec::new(), |t| t.omega.clone()),
            burnt: self.burnt_start.clone(),
            gases: self.gases.clone(),
        }
    }

    pub fn opening(&self, place: Place) -> Option<&OpeningValue> {
        self.openings.iter().find(|o| o.place == place)
    }

    /// Loss of total pressure from one opening to another, Pa.
    pub fn pressure_loss(&self, from: Place, to: Place) -> Option<f64> {
        Some(self.opening(from)?.total_pressure - self.opening(to)?.total_pressure)
    }
}
