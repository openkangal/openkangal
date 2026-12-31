// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is followed: a liquid, walls, what comes in, and for how long.

use super::Inflow;
use crate::error::ParticleError;
use crate::room::Room;
use crate::walls::Wall;
use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Liquid {
    /// kg/m³.
    pub density: f64,
    /// Pa·s.
    pub viscosity: f64,
}

#[derive(Clone, Debug)]
pub struct Study {
    pub liquid: Liquid,
    /// How far the parcels are apart, m: each stands for a cube of this side.
    pub spacing: f64,
    pub walls: Vec<Wall>,
    /// Where parcels are at the start ([`crate::hollow()`] with this spacing),
    /// at rest under the pressure of what is above them.
    pub start: Vec<DVec3>,
    pub inflows: Vec<Inflow>,
    /// m/s².
    pub gravity: DVec3,
    /// What leaves it is gone.
    pub room: Room,
    /// s.
    pub end: f64,
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// The fastest the liquid will flow, m/s; `None`: from the walls, what
    /// comes in and the height it can fall. The liquid is made so soft that its
    /// sound is ten times as fast, which keeps its density within 1 %.
    pub fastest: Option<f64>,
    /// The part of the damping of sound waves that every such method needs:
    /// 0.01 to 0.1.
    pub calming: f64,
    /// Does it stick to walls, as thick liquids do in thin layers? Else it
    /// slides along them: right when its layer at the wall is thinner than a
    /// parcel.
    pub sticks: bool,
    /// So many moments are kept for pictures, evenly spread.
    pub frames: usize,
    /// So many points a curve over the time has.
    pub samples: usize,
    /// The pushes on the walls are averaged from this time on, s.
    pub measured_from: f64,
    /// More parcels than this are refused.
    pub most: usize,
    pub threads: Option<usize>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            fastest: None,
            calming: 0.02,
            sticks: false,
            frames: 60,
            samples: 200,
            measured_from: 0.0,
            most: 2_000_000,
            threads: None,
        }
    }
}

/// Where a run stands.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// s.
    pub time: f64,
    pub part: f64,
    pub parcels: usize,
}

/// The reach of a parcel is twice this many spacings.
pub(super) const SMOOTH: f64 = 1.3;
/// The speed of sound by the fastest flow.
const SOUND: f64 = 10.0;
/// A step is this part of the time sound needs over the smoothing length, and
/// of that shear needs.
const OF_SOUND: f64 = 0.25;
const OF_SHEAR: f64 = 0.125;

impl Study {
    /// kg.
    pub fn parcel(&self) -> f64 {
        self.liquid.density * self.spacing.powi(3)
    }

    /// Upwards; nothing without weight.
    pub(super) fn up(&self) -> DVec3 {
        -self.gravity.normalize_or_zero()
    }

    /// m/s.
    pub fn sound(&self, settings: &Settings) -> f64 {
        let told = || {
            let walls = self.walls.iter().map(Wall::fastest);
            let inflows = self.inflows.iter().map(|i| i.velocity.length());
            let first = walls.chain(inflows).fold(0.0, kangal_field::larger);
            // From the highest place it is at or comes from to the lowest one
            // it can get to: a wall or, without one, itself.
            let up = self.up();
            let own = self
                .start
                .iter()
                .chain(self.inflows.iter().flat_map(|i| i.area.iter().flatten()));
            let own = || own.clone().map(|p| p.dot(up));
            let top = own().fold(f64::NEG_INFINITY, f64::max);
            let walls = self.walls.iter().flat_map(|w| &w.points).map(|p| p.dot(up));
            let bottom = walls.chain(own()).fold(f64::INFINITY, f64::min);
            let fall = self.gravity.length() * (top - bottom + self.spacing).max(0.0);
            (first * first + 2.0 * fall).sqrt()
        };
        SOUND * settings.fastest.unwrap_or_else(told).max(1e-3)
    }

    /// s.
    pub fn safe_step(&self, settings: &Settings) -> f64 {
        let h = SMOOTH * self.spacing;
        let sound = OF_SOUND * h / self.sound(settings);
        let thick = self.liquid.viscosity / self.liquid.density;
        if thick > 0.0 {
            sound.min(OF_SHEAR * h * h / thick)
        } else {
            sound
        }
    }

    pub(crate) fn check(&self, settings: &Settings) -> Result<(), ParticleError> {
        let l = &self.liquid;
        let good = l.density.is_finite()
            && l.density > 0.0
            && l.viscosity.is_finite()
            && l.viscosity >= 0.0;
        if !good {
            return ParticleError::input("the density or the viscosity cannot be used");
        }
        if !(self.spacing.is_finite() && self.spacing > 0.0) {
            return ParticleError::input("the size of the parcels has to be above 0");
        }
        self.walls.iter().try_for_each(Wall::check)?;
        self.inflows.iter().try_for_each(Inflow::check)?;
        if self.start.is_empty() && self.inflows.is_empty() {
            return ParticleError::input("there is no liquid: none at the start, none comes in");
        }
        if !self.start.iter().all(|p| p.is_finite()) {
            return ParticleError::input("a parcel of the start cannot be used");
        }
        if !self.gravity.is_finite() || !self.room.is_usable() {
            return ParticleError::input("the weight or the room cannot be used");
        }
        if !(self.end.is_finite() && self.end > 0.0) {
            return ParticleError::input("the time to follow has to be above 0");
        }
        if settings
            .fastest
            .is_some_and(|v| !(v.is_finite() && v > 0.0))
        {
            return ParticleError::input("the fastest flow has to be above 0");
        }
        if !(0.0..=1.0).contains(&settings.calming) {
            return ParticleError::input("the calming is from 0 to 1");
        }
        Ok(())
    }
}
