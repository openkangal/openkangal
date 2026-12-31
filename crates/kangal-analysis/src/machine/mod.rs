// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motors and generators drawn as solids (docs/design/machines.md): the crate
//! that solves, `kangal-machine`, knows outlines in a plane; here the solids
//! are cut across their axis, and its answer is brought back to them.
//!
//! Units: mm, s, V, A; torques in N·m, flux densities in V·s/mm², heat in W.

mod cage;
mod compute;
mod picture;
mod section;
#[cfg(test)]
mod tests;

pub use cage::{compute_cage, CageCase, CageResult};
pub use compute::compute_machine;
pub use picture::MachinePicture;
pub use section::{axis_of, Across};

pub use kangal_electro::MU_0;
pub use kangal_machine::cage::AtSlip;
pub use kangal_machine::cut_edges::CutEdges;
pub use kangal_machine::drawing::{Asked, Machine, Magnetised, Stuff};
pub use kangal_machine::forces::{Forces, Push};
pub use kangal_machine::losses::{Copper, Sheets};
pub use kangal_machine::map::{Map, Running, Supply};
pub use kangal_machine::running::{Axes, Idle, Loaded};
pub use kangal_machine::slant::Slant;
pub use kangal_machine::switched::{Switches, Trembling};
pub use kangal_machine::winding::Winding;
pub use kangal_machine::{Magnet as Magnetisation, PHASES};

use crate::AnalysisError;
use glam::DVec3;
use kangal_electro::magnetic::BhCurve;
use kangal_field::PlacedHeat;
use kangal_geom::brep::Solid;
use std::sync::Arc;

/// Iron with a curve through points `[H, B]` in A/mm and V·s/mm², of which only
/// `stacked` of the length is iron: between the sheets the flux goes through
/// something like air.
pub fn iron_of(points: &[[f64; 2]], stacked: f64) -> Result<Stuff, AnalysisError> {
    let own: Vec<[f64; 2]> = points
        .iter()
        .map(|&[h, b]| [h, stacked * b + (1.0 - stacked) * MU_0 * h])
        .collect();
    let curve = BhCurve::new(&own).map_err(|e| AnalysisError::Condition(e.to_string()))?;
    Ok(Stuff::Iron(Arc::new(curve)))
}

#[derive(Clone, Debug)]
pub struct MachineBody<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub stuff: Stuff,
    /// Its current, when its phase is given: turns of each phase through every
    /// face of the section, towards the positive end of the axis.
    pub turns: Option<[f64; PHASES]>,
    pub magnet: Option<WayOfMagnet>,
    /// Ohm mm.
    pub resistivity: Option<f64>,
    /// A/mm.
    pub coercivity: Option<f64>,
}

/// The direction given to one magnet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WayOfMagnet {
    /// The same everywhere, along this vector as far as it lies across the
    /// axis.
    Along(DVec3),
    /// Away from the axis, or towards it.
    Round { outwards: bool },
}

#[derive(Clone, Debug)]
pub struct MachineCase<'a> {
    pub bodies: Vec<MachineBody<'a>>,
    /// A point of the axis and its direction; `None`: that of the largest round
    /// face.
    pub axis: Option<(DVec3, DVec3)>,
    /// How far the section lies from the middle of the magnets, mm.
    pub off_middle: f64,
    /// `size` and the rest of what the drawing does not tell; `off` is found
    /// here.
    pub asked: Asked,
    /// Of the iron, mm; `None`: as drawn.
    pub long: Option<f64>,
    pub copper: CopperOf,
    /// `None`: the heat of the iron is not computed.
    pub sheets: Option<Sheets>,
    /// A, the peak of a phase, and the angle ahead of the `q` axis.
    pub current: f64,
    pub advance: f64,
    /// 1/min.
    pub speed: f64,
    /// Angles of the rotor over half a period.
    pub steps: usize,
    /// At most so many pictures.
    pub pictures: usize,
    pub range: Option<Range>,
    pub slant: Slant,
    /// How far the rotor stands off the middle, mm.
    pub aside: f64,
    /// `None`: the voltages are sines.
    pub switches: Option<Switches>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopperOf {
    /// The part of the drawn conductors that is metal.
    pub filled: f64,
    /// mm at each end; `None`: by the way from slot to slot.
    pub around_end: Option<f64>,
    pub paths: usize,
}

/// The whole range is wanted, not one point alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub supply: Supply,
    /// 1/min.
    pub fastest: f64,
    /// Rotor angles for each current.
    pub steps: usize,
}

/// What the whole range shows.
#[derive(Clone, Debug)]
pub struct WholeRange {
    pub map: Map,
    pub supply: Supply,
    /// The speed up to which all of the torque is there, 1/min.
    pub corner: f64,
    /// The most torque over the speed.
    pub limits: Vec<Running>,
    /// With the least heat, for torques from small to large over the speed.
    pub levels: Vec<(f64, Vec<Running>)>,
}

#[derive(Clone, Debug, Default)]
pub struct MachineResult {
    /// Heights of the section and of the iron, mm.
    pub long: f64,
    pub gap: f64,
    pub slots: usize,
    /// So much of the whole was computed: one of these.
    pub sectors: usize,
    pub winding: Option<Winding>,
    pub idle: Idle,
    pub loaded: Loaded,
    /// The point asked for: as a [`Running`], with the losses at that speed.
    pub running: Running,
    /// Of a phase, ohm; `None`: the conductors have no resistivity.
    pub resistance: Option<f64>,
    /// The length of a conductor at one end, mm.
    pub around_end: f64,
    /// Effective, in the metal of the conductors, A/mm².
    pub density: f64,
    /// W: windings, standing iron, turning iron.
    pub heat: [f64; 3],
    /// The strongest flux density in iron that stands and that turns, away
    /// from single corners (all but a hundredth of the area is below), V·s/mm².
    pub strongest: [f64; 2],
    /// Of the magnets, the least of them, A/mm.
    pub coercivity: Option<f64>,
    pub range: Option<WholeRange>,
    /// Of the ends of the coils, H of a phase; `None`: the way of the coils is
    /// not known.
    pub ends: Option<f64>,
    pub forces: Forces,
    /// The most the rotor is pulled aside, N, when it stands off the middle of
    /// two pairs of poles or more.
    pub pulled: Option<f64>,
    pub trembling: Option<Trembling>,
    pub picture: MachinePicture,
    /// The heat by place, in the bodies as listed in the case.
    pub placed: PlacedHeat,
    pub triangles: usize,
    pub notes: Vec<String>,
}
