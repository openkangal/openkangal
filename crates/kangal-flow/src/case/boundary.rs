// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens at the boundaries of a region.

use crate::gases::GASES;
use glam::DVec3;
use std::sync::Arc;

/// A boundary of the region. Numbers are the caller's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A face of the part.
    Wall(u32),
    /// A plane that closes an opening.
    Opening(u32),
    /// A side of the box: 0 to 5 for low x, high x, low y, high y, low z,
    /// high z.
    Side(u8),
}

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const SIDES: [&str; 6] = ["low x", "high x", "low y", "high y", "low z", "high z"];
        match *self {
            Place::Wall(n) => write!(f, "face {n}"),
            Place::Opening(n) => write!(f, "opening {n}"),
            Place::Side(n) => match SIDES.get(usize::from(n)) {
                Some(side) => write!(f, "the {side} side of the box"),
                None => write!(f, "side {n} of the box"),
            },
        }
    }
}

/// What happens at a boundary. A wall without a condition stands still and
/// lets no heat through; a side without one is a plane of symmetry; an
/// opening must have one.
#[derive(Clone, Debug)]
pub enum Condition {
    Wall(Wall),
    /// The velocity is known, in or out.
    Velocity(Velocity, Entering),
    /// The volume per second that enters, m³/s (negative: leaves), spread
    /// evenly.
    VolumeFlow(f64, Entering),
    /// The static pressure is known, Pa. Fluid that an eddy draws back in through
    /// an outlet comes from surroundings that are still at this pressure.
    Pressure(f64, Entering),
    /// The same with a pressure by the place, as behind a wheel, where the swirl presses
    /// outwards.
    PressureBy(ByPlace, Entering),
    /// Still surroundings of this pressure, Pa: what enters is sped up from
    /// rest, what leaves blows out against it.
    OpenAir(f64, Entering),
    /// The same behind a grille or a screen that takes `loss` times the dynamic
    /// pressure of what passes it.
    Grille {
        pressure: f64,
        loss: f64,
        entering: Entering,
    },
    /// The static pressure is this on average, Pa, and over the end it differs as the
    /// flow brings it: behind a bend, or with swirl. What an eddy draws back in comes
    /// from still surroundings.
    MeanPressure(f64, Entering),
    /// Nothing passes and nothing rubs.
    Symmetry,
}

impl Condition {
    /// What comes in there.
    pub fn entering(&self) -> Option<&Entering> {
        match self {
            Condition::Velocity(_, e)
            | Condition::VolumeFlow(_, e)
            | Condition::Pressure(_, e)
            | Condition::PressureBy(_, e)
            | Condition::OpenAir(_, e)
            | Condition::MeanPressure(_, e)
            | Condition::Grille { entering: e, .. } => Some(e),
            Condition::Wall(_) | Condition::Symmetry => None,
        }
    }
}

/// A velocity over a boundary, m/s.
#[derive(Clone)]
pub enum Velocity {
    /// Square to the boundary, into the region.
    Normal(f64),
    Vector(DVec3),
    /// By the place.
    Field(Arc<dyn Fn(DVec3) -> DVec3 + Send + Sync>),
}

impl std::fmt::Debug for Velocity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Velocity::Normal(v) => write!(f, "Normal({v})"),
            Velocity::Vector(v) => write!(f, "Vector({v})"),
            Velocity::Field(_) => write!(f, "Field"),
        }
    }
}

/// What the fluid brings with it where it enters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entering {
    /// Any scale; differences count. K or °C.
    pub temperature: f64,
    /// Velocity fluctuation as a part of the velocity.
    pub turbulence: f64,
    /// Turbulent over molecular viscosity.
    pub viscosity_ratio: f64,
    /// Amount of the carried substance, 0 to 1; with burning, of the stream of fuel.
    pub substance: f64,
    /// The part of the mass that is each of `Case::gases`, in their order.
    pub gases: [f64; GASES],
}

impl Default for Entering {
    fn default() -> Self {
        Entering {
            temperature: 20.0,
            turbulence: 0.05,
            viscosity_ratio: 10.0,
            substance: 0.0,
            gases: [0.0; GASES],
        }
    }
}

/// A solid boundary.
#[derive(Clone, Debug, Default)]
pub struct Wall {
    pub motion: Motion,
    pub heat: WallHeat,
    /// Height of the sand grains that rub as this wall does, m.
    pub roughness: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Motion {
    #[default]
    Still,
    /// m/s, along the wall.
    Sliding(DVec3),
    /// About an axis, rad/s by the right hand.
    Turning(Axis),
    /// Not a wall for the flow: it slides along without friction.
    Slip,
}

/// A turning motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub through: DVec3,
    /// Direction times speed, rad/s.
    pub rate: DVec3,
}

impl Axis {
    pub fn velocity(&self, at: DVec3) -> DVec3 {
        self.rate.cross(at - self.through)
    }
}

/// A value by the place.
#[derive(Clone)]
pub struct ByPlace(pub Arc<dyn Fn(DVec3) -> f64 + Send + Sync>);

impl std::fmt::Debug for ByPlace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ByPlace")
    }
}

#[derive(Clone, Debug, Default)]
pub enum WallHeat {
    /// No heat passes. Between fluid and a solid that is computed too, heat
    /// passes freely whatever stands here.
    #[default]
    Insulated,
    Temperature(f64),
    /// As another study of the part found it.
    TemperatureBy(ByPlace),
    /// Into the region, W/m².
    Flux(f64),
    FluxBy(ByPlace),
    /// Exchange with surroundings behind the wall: W/(m² K), temperature.
    Film(f64, f64),
}
