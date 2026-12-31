// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where fluid enters and leaves a case, and what its walls do.

use crate::structure::BodyFace;
use glam::DVec3;
use kangal_flow::GASES;

/// Where fluid passes in or out.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    /// Each a flat face with holes, or the wall of a passage; of a body of
    /// fluid the flat faces themselves.
    pub faces: Vec<BodyFace>,
    pub passes: Passes,
    /// Of what enters, °C.
    pub temperature: f64,
    /// The part of it that is the carried substance, or the stream of fuel, 0 to 1.
    pub share: f64,
    /// The part of its mass that is each of the gases mixed into it (`RoomAir::mixture`).
    pub gases: [f64; GASES],
    pub more: EndMore,
}

/// What is as usual at most ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EndMore {
    /// How far the speed of what enters wavers, as a part of it, with eddies of
    /// 0.07 of the bore.
    pub stir: Option<f64>,
    /// So steeply it turns about the middle of its opening, rad, by the right hand
    /// about the way in.
    pub swirl: f64,
    /// Of an open end: a grille takes so many times the dynamic pressure.
    pub loss: f64,
    /// Of an open end: its pressure holds on average only.
    pub even: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Passes {
    /// Into the region at this mean speed, m/s; negative: out of it.
    Speed(f64),
    /// Into the region through all its faces together, m³/s.
    Volume(f64),
    /// The same, kg/s.
    Mass(f64),
    /// It opens into still surroundings of this pressure, Pa.
    Open(f64),
}

/// What a wall does to the fluid.
#[derive(Clone, Debug, PartialEq)]
pub struct AtWall {
    pub faces: Vec<BodyFace>,
    pub does: Does,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// It has this temperature, °C.
    Temperature(f64),
    /// It passes heat to the fluid: through each area, W/m², or all its faces
    /// together, W.
    Flux(f64),
    Heat(f64),
    /// Behind it is something of a temperature, °C, with an exchange of
    /// W/(m² K).
    Film(f64, f64),
    /// It turns about the line through a point (mm), rad/s by the right hand.
    Turns(DVec3, DVec3),
    /// It stands still, also in a zone that turns.
    Still,
    /// It is no wall, but the plane the flow is mirrored at.
    Slips,
    /// It slides along itself, m/s.
    Slides(DVec3),
    /// Height of its sand grains, mm.
    Rough(f64),
    /// The part of a black body's light it sends out and takes up, 0 to 1, and the part of the
    /// sun's it takes up; `None`: the same.
    Shines {
        gives: f64,
        takes: Option<f64>,
    },
    /// Fluid enters through it all over, as through a porous wall or many small holes.
    Blows(Blows),
}

/// What enters through a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blows {
    /// Through all its faces together, never [`Passes::Open`].
    pub passes: Passes,
    /// °C.
    pub temperature: f64,
    /// The part of it that is the carried substance, or the stream of fuel, 0 to 1.
    pub share: f64,
    /// As [`End::gases`].
    pub gases: [f64; GASES],
}
