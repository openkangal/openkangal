// SPDX-License-Identifier: AGPL-3.0-or-later
//! The electric field of solids with voltages and charges on their faces, the
//! magnetic field of currents and magnets, and the room around them
//! (docs/design/electro.md): the crate that solves, `kangal-electro`, knows no
//! solids; here they are meshed, and its answer is brought back to them.
//!
//! Units: mm, V, C, A, J, N and N·mm; electric fields in V/mm, magnetic ones
//! in A/mm, flux densities in V·s/mm².

mod alternating;
mod alternating_result;
mod chopped;
mod circuits;
mod conductors;
mod electric;
mod extra;
mod faces;
mod gap;
mod leaking;
mod losses;
mod magnetic;
mod magnetic_result;
mod magnets;
mod over_frequency;
mod result;
mod skins;
mod space;
mod stretch;
mod timed;
mod windings;
mod wires;

pub use alternating::{
    compute_alternating, compute_alternating_finer, AlternatingCase, AlternatingExtra, Still,
};
pub use alternating_result::{
    AlternatingBodyResult, AlternatingResult, AlternatingWinding, SkinResult,
};
pub use chopped::WaveHeat;
pub use circuits::{CircuitCase, CircuitResult};
pub use electric::{compute_electric, compute_electric_finer};
pub use extra::{Before, MagneticExtra, SheetGrain, SheetStack};
pub use faces::{MetalCoat, SkinRule, SkinRuleResult};
pub use gap::GapStart;
pub use leaking::{LeakResult, Stands};
pub use losses::KeptLosses;
pub use magnetic::{
    compute_magnetic, compute_magnetic_finer, MagneticBody, MagneticCase, MagneticGives,
    MagneticLaw, MagneticSource, Magnetized, Way,
};
pub use magnetic_result::{
    MagnetLeft, MagnetResult, MagneticBodyResult, MagneticResult, WindingResult,
};
pub use over_frequency::{worst_skin, AtFrequency};
pub use result::{ElectricBodyResult, ElectricResult, ElectrodeResult};
pub(crate) use skins::Skins;
pub(crate) use space::{space, Space};
pub use space::{Cut, SpaceRoom};
pub use stretch::{StretchResult, Stretches};

pub use kangal_electro::circuit;
pub use kangal_electro::gas::{Filling, Gas};
pub use kangal_electro::magnetic::{CoreLoss, PullTable, Row as TimedRow};
pub use kangal_electro::{RoundEdge, WallEdge};
pub use timed::{
    compute_pull, compute_timed, FieldCourse, Moved, PullResult, TimedCase, TimedResult,
    TimedWinding,
};
pub use wires::Wire;

use crate::structure::BodyFace;
use crate::MeshSpec;
use kangal_geom::brep::Solid;

/// Bodies, what charges them, and the room around them.
#[derive(Clone, Debug)]
pub struct ElectricCase<'a> {
    pub bodies: Vec<ElectricBody<'a>>,
    pub sources: Vec<ElectricSource>,
    pub room: SpaceRoom,
    /// What fills the room.
    pub around: Insulator,
    /// The gas in the room, when the voltage is wanted at which it starts to
    /// conduct.
    pub gas: Option<Filling>,
    /// The field changes linearly inside an element, not even.
    pub second_order: bool,
    pub stands: Stands,
}

#[derive(Clone, Debug)]
pub struct ElectricBody<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub mesh: MeshSpec,
    pub made_of: MadeOf,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MadeOf {
    /// The voltage is the same all over it.
    Conductor,
    Insulator(Insulator),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insulator {
    /// Over that of empty space.
    pub permittivity: f64,
    /// V/mm; `None`: not known.
    pub strength: Option<f64>,
    /// The permittivity along X, Y and Z, when it is not the same.
    pub along: Option<[f64; 3]>,
    /// Ω·mm along X, Y and Z; `None`: not known.
    pub resistivity: Option<[f64; 3]>,
    /// The tangent of the loss angle.
    pub loss: f64,
}

impl Default for Insulator {
    /// Empty space.
    fn default() -> Self {
        Insulator {
            permittivity: 1.0,
            strength: None,
            along: None,
            resistivity: None,
            loss: 0.0,
        }
    }
}

/// A voltage or a charge on faces. On a face of a conductor it is that of
/// the whole body.
#[derive(Clone, Debug, PartialEq)]
pub struct ElectricSource {
    pub name: String,
    pub on: Vec<BodyFace>,
    pub gives: Gives,
    /// Degrees by which a voltage that alternates runs ahead.
    pub ahead: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gives {
    /// V. On a face of an insulator there is a thin coating with it.
    Voltage(f64),
    /// C, spread evenly over faces of insulators.
    Charge(f64),
    /// C, spread evenly through the insulators the faces belong to.
    ChargeInside(f64),
}

#[cfg(test)]
#[path = "electro_tests.rs"]
mod tests;

#[cfg(test)]
mod alternating_tests;
#[cfg(test)]
mod magnetic_tests;
