// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed wheels as exact solids (docs/design/bladed-wheel.md): a turned hub,
//! rows of blades standing on it with root fillets, their tips cut along a
//! line of the meridian or carried by an outer ring.
//!
//! The faces are built where they belong instead of being cut by booleans:
//! one blade of every row is laid out once ([`patches`]), its edges on the
//! hub and at the tip lie on those surfaces within the modelling tolerance,
//! and the crown repeats it by turning it ([`build`]). The result passes
//! [`kangal_kernel::check_solid`].

mod body;
mod build;
mod clear;
mod draft;
mod error;
mod maker;
mod outline;
mod passage;
mod patches;
mod seam;
#[cfg(test)]
mod tests;

pub use body::{Turned, TurnedFace};
pub use build::build;
pub(crate) use clear::{nearest, side};
pub use draft::draft;
pub use error::WheelError;
pub use passage::{casing, passage, PassageFace};
pub(crate) use patches::{place, through_grid};

use crate::blade::{Camber, Skin, Wall};
use kangal_kernel::brep::Solid;

/// A row of equal blades.
#[derive(Clone, Debug)]
pub struct Row {
    pub skin: Skin,
    pub count: usize,
}

/// The outer end of the blades.
#[derive(Clone, Debug)]
pub enum Outer {
    /// Free tips along this line.
    Tip(Wall),
    /// A turned ring that carries them.
    Ring(Turned),
}

/// Everything a wheel is built from.
#[derive(Clone, Debug)]
pub struct Wheel {
    pub hub: Turned,
    pub outer: Outer,
    /// The blades end on this radius with the rim of the wheel (their tails
    /// are [`crate::blade::Tail::Cut`]); `None`: they stand clear of the rim.
    pub rim: Option<f64>,
    /// The full blades, then the splitters between them.
    pub rows: Vec<Row>,
    /// The wall of the housing the blades turn in.
    pub casing: crate::blade::Meridian,
}

impl Wheel {
    /// The cambers of the rows.
    fn cambers(&self) -> Vec<&Camber> {
        self.rows.iter().map(|r| &r.skin.shape().camber).collect()
    }
}

/// Which part of a blade a face is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BladeFace {
    /// The side turned towards +Z's turning, and the other one.
    Plus,
    Minus,
    Leading,
    Trailing,
    Tip,
}

/// Which band of a blade, from the hub outwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Band {
    HubFillet,
    Blade,
    RingFillet,
}

/// What a face of the wheel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WheelFace {
    Hub(TurnedFace),
    Ring(TurnedFace),
    /// A face around the passage of one sector.
    Passage(PassageFace),
    Blade {
        row: usize,
        index: usize,
        face: BladeFace,
        band: Band,
    },
}

/// A wheel and what each of its faces is.
#[derive(Clone, Debug)]
pub struct Built {
    pub solid: Solid,
    pub faces: Vec<WheelFace>,
}
