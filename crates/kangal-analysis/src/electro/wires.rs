// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wire a coil is wound of, for its loss in an alternating field
//! (docs/design/electro.md, "The wire of a coil").

use super::alternating::Driven;
use super::conductors::refused;
use super::space::Space;
use crate::AnalysisError;
use glam::DVec3;
use kangal_electro::magnetic::{AlternatingState, Flow, RoundWire, DENSEST};
use kangal_electro::ElectroMesh;
use std::f64::consts::TAU;

/// Round wire, or several strands of it side by side in each turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    /// mm, of the metal of one strand.
    pub diameter: f64,
    pub strands: u32,
}

impl Wire {
    /// Of a metal that conducts so many S/mm.
    pub(super) fn of(self, conductivity: f64) -> RoundWire {
        RoundWire {
            diameter: self.diameter,
            strands: f64::from(self.strands),
            conductivity,
        }
    }
}

/// The part of the section of a coil its `turns` of `wire` fill, such that
/// `turns² · R / part` is the resistance of the wire by its length.
pub(super) fn filled_by(
    name: &str,
    wire: Wire,
    turns: f64,
    flow: &Flow,
    mesh: &ElectroMesh,
) -> Result<f64, AnalysisError> {
    if !(wire.diameter > 0.0 && wire.diameter.is_finite() && wire.strands > 0) {
        return refused(name, "its wire has no thickness");
    }
    let (mut length, mut square) = (0.0, 0.0);
    for (t, j) in &flow.density {
        let (volume, size) = (mesh.volume(*t as usize), DVec3::from(*j).length());
        length += volume * size;
        square += volume * size * size;
    }
    let metal = turns * wire.of(1.0).section();
    let part = metal * square / length;
    if !(part <= DENSEST) {
        let why = format!(
            "{turns} turns of {} x {} mm have {metal:.1} mm² of metal, and the coil has a section \
             of {:.1} mm²: round wires fill {:.0} % at most",
            wire.strands,
            wire.diameter,
            length / square,
            100.0 * DENSEST
        );
        return refused(name, &why);
    }
    Ok(part)
}

/// The most a wire that was not told may lose beyond a steady current.
const MORE: f64 = 0.1;

/// How thick (mm) the round wire of coil `d` may be until the field in the
/// coil makes it lose a tenth more than a steady current: for wires thinner
/// than their skin, whose loss in a field `B` is `σ ω² B² d² / 16`.
pub(super) fn still_thin(
    d: &Driven,
    space: &Space,
    state: &AlternatingState,
    conductivity: f64,
    frequency: f64,
) -> Option<f64> {
    let (body, resistivity) = d.wire?;
    // Ω·mm over the part that is metal.
    let over = resistivity?;
    let filled = 1.0 / (conductivity * over);
    let (mut steady, mut drawn) = (0.0, 0.0);
    for t in (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] as usize == body + 1) {
        let square = |[a, b]: [[f64; 3]; 2]| {
            DVec3::from(a).length_squared() + DVec3::from(b).length_squared()
        };
        let volume = space.mesh.volume(t);
        steady += volume * over * square(state.current[t]);
        drawn += volume * filled * conductivity * (TAU * frequency).powi(2) * square(state.flux[t])
            / 16.0;
    }
    (steady > 0.0 && drawn > 0.0).then(|| (MORE * steady / drawn).sqrt())
}
