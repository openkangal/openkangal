// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computation over time is made of.

use super::Stretch;
use crate::magnetic::MagneticModel;
use crate::ElectroError;
use kangal_field::vec3::V3;

pub struct TimedModel<'a> {
    /// The bodies where they are drawn. Its windings are empty: the coils
    /// below take their place.
    pub field: MagneticModel<'a>,
    /// S/mm of each region in which currents can go around; 0: none do.
    pub conductivity: Vec<f64>,
    pub coils: Vec<TimedCoil>,
    /// How the room follows the body that moves; none: all stand still.
    pub stretch: Option<&'a Stretch>,
}

/// Many thin wires with one current.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedCoil {
    pub name: String,
    pub turns: f64,
    /// 1/mm², for 1 A in all turns together ([`crate::magnetic::ring`]).
    pub density: Vec<(u32, V3)>,
    pub fed: Fed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fed {
    /// Its course is in A, in one turn.
    Current,
    /// Its course is in V, before so many ohm in all: those of the coil too.
    Voltage(f64),
}

impl TimedModel<'_> {
    pub(super) fn check(&self) -> Result<(), ElectroError> {
        let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
        self.field.check()?;
        if !self.field.windings.is_empty() {
            return bad("a winding beside the coils over time");
        }
        let positive = |v: f64| v > 0.0 && v.is_finite();
        let regions = self.field.materials.len();
        let known = self.conductivity.len() == regions;
        if !known || !self.conductivity.iter().all(|k| *k == 0.0 || positive(*k)) {
            return bad("the conductivities");
        }
        if self.conductivity[0] != 0.0 {
            return bad("a room that conducts");
        }
        let count = self.field.mesh.tets.len();
        for c in &self.coils {
            let there =
                |(t, j): &(u32, V3)| (*t as usize) < count && j.iter().all(|v| v.is_finite());
            if !positive(c.turns) || !c.density.iter().all(there) {
                return bad(&format!("the turns of {}", c.name));
            }
            if matches!(c.fed, Fed::Voltage(r) if !positive(r)) {
                return bad(&format!("the resistance of {}", c.name));
            }
        }
        Ok(())
    }
}
