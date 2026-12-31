// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electromagnetic waves in and around solids (docs/design/waves.md): the
//! crate that solves, `kangal-waves`, knows no solids; here they are meshed, and
//! its answer is brought back to them. Beside them stands the matrix of
//! conductors, from the fields at rest of [`crate::electro`].
//!
//! Units: mm, s, V, A, W; frequencies in Hz.

mod antenna;
mod antenna_rows;
mod body;
mod conductors;
mod emission;
mod mesh;
mod near;
mod pattern;
mod picture;
mod ports;
mod pulse;
mod resonator;
mod seen;
#[cfg(test)]
mod tests;
mod tissue;

pub use antenna::{AntennaResult, AntennaRoom, AntennaWanted, Side, SplitCut};
pub use antenna_rows::AntennaRows;
pub use body::{compute_wave_body, BodyAsked, BodyResult, MetBody, Polarised, WaveFrom};
pub use conductors::{conductor_matrix, Conductor, ConductorCase, ConductorResult, PairOfLine};
pub use emission::{EmissionAsked, Signal};
pub use kangal_waves::cell::{Field, Order, Stuff};
pub use kangal_waves::far::{ArrayPattern, Lattice, PhaseCentre, Row, RowBeam, Split, Taper};
pub use near::{Near, NearPoint};
pub use pattern::{
    compute_wave_pattern, Behind, Leaves, Over, PassedPoint, PatternAsked, PatternResult,
};
pub use picture::{WavePicture, WaveSkin};
pub use ports::{compute_ports, Driven, PortsAsked, PortsResult, Together, TogetherPort};
pub use pulse::{compute_pulse, PulseAsked, PulsePoint, PulseResult};
pub use resonator::{compute_resonator, Resonances, Resonating, ResonatorResult};
pub use seen::{InPairs, Seen};
pub use tissue::{SkinFlow, Tissue, SKIN};

pub use kangal_waves::{
    decibel, touchstone, water, Coat, Conducts, Fill, Medium, Metal, PortKind, PortMode, Roughness,
    Sheet, Spread, WallKind,
};

use crate::structure::BodyFace;
use crate::{AnalysisError, MeshSpec};
use kangal_geom::brep::Solid;
use kangal_waves::WaveError;

/// Bodies and what a wave meets in them.
#[derive(Clone, Debug)]
pub struct WaveCase<'a> {
    pub bodies: Vec<WaveBody<'a>>,
    /// What fills hollows no body stands for, and the room around.
    pub around: Medium,
    /// What closes the bodies on the outside where nothing else is said.
    pub outside: Metal,
    pub walls: Vec<WaveWall>,
    pub ports: Vec<WavePort>,
    /// The field changes linearly inside an element, not evenly.
    pub second_order: bool,
}

#[derive(Clone, Debug)]
pub struct WaveBody<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub mesh: MeshSpec,
    pub fill: Fill,
    /// kg/mm³, for what is lost by mass.
    pub density: Option<f64>,
}

/// What faces do to a wave.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveWall {
    pub on: Vec<BodyFace>,
    pub kind: WallKind,
    /// Of parts of a circuit on the faces: the way from one conductor to the
    /// other, mm. Their width follows from the area.
    pub apart: Option<f64>,
}

/// Where a wave comes in and goes out.
#[derive(Clone, Debug, PartialEq)]
pub struct WavePort {
    pub name: String,
    pub on: Vec<BodyFace>,
    pub kind: PortKind,
}

fn wave_error(e: WaveError) -> AnalysisError {
    match e {
        WaveError::Stopped => AnalysisError::Stopped,
        WaveError::Solve(why) => AnalysisError::Solve(why),
        WaveError::NoSpace => AnalysisError::Condition(
            "no wave can be here: every body is of metal, and none encloses a hollow. Draw the \
             inside as a body of its own, of air for example"
                .into(),
        ),
        e => AnalysisError::Condition(e.to_string()),
    }
}
