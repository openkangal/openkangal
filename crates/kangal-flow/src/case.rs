// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flow is computed from: the fluid, what happens at the faces, and
//! what is asked for. SI units: m, kg, s, K, Pa, W.

mod boundary;
mod fluid;
mod turbulence;

pub use boundary::{Axis, ByPlace, Condition, Entering, Motion, Place, Velocity, Wall, WallHeat};
pub use fluid::{Fluid, Solid};
pub use turbulence::{Corrections, Followed, Onset, Tuning, Turbulence};

use crate::blades::BladedDisc;
use crate::bodies::Bodies;
use crate::burning::Burning;
use crate::fluid::{Changes, Other};
use crate::gases::Gases;
use crate::shine::Shine;
use crate::spray::Fed;
use crate::zones::Zone;
use glam::DVec3;
use std::sync::Arc;

/// The flow to compute.
#[derive(Clone, Debug)]
pub struct Case {
    pub fluid: Fluid,
    /// How the fluid changes with its temperature and its shear.
    pub changes: Changes,
    /// Fluids kept apart from the first by walls.
    pub others: Vec<Other>,
    /// Needed when the region has solid cells and `bodies` does not tell of them.
    pub solid: Option<Solid>,
    /// Several bodies, each of its own matter.
    pub bodies: Option<Bodies>,
    /// The last one named for a place holds.
    pub conditions: Vec<(Place, Condition)>,
    pub turbulence: Turbulence,
    pub corrections: Corrections,
    pub heat: Heat,
    /// What the friction in the fluid costs warms it.
    pub rubs_warm: bool,
    /// A force on every cubic metre, N/m³: drives a flow that repeats.
    pub drive: DVec3,
    /// Parts of the region with rules of their own.
    pub zones: Vec<Zone>,
    /// Wheels of blades the cells do not know.
    pub rotors: Vec<BladedDisc>,
    /// Spreading of a carried substance, m²/s; `None`: none is carried.
    pub substance: Option<f64>,
    /// Gases beside the fluid, which is then the gas they are mixed into.
    pub gases: Option<Gases>,
    /// How long ago what is in each place came in.
    pub age: bool,
    /// The fluid is air and gas that burns.
    pub burning: Option<Burning>,
    /// What flies through a steady flow gives it in each cell.
    pub fed: Option<Fed>,
    /// Its walls shine at each other, beside a flow that carries heat.
    pub shine: Option<Arc<Shine>>,
}

impl Case {
    /// A laminar flow without heat.
    pub fn new(fluid: Fluid) -> Case {
        Case {
            fluid,
            changes: Changes::default(),
            others: Vec::new(),
            solid: None,
            bodies: None,
            conditions: Vec::new(),
            turbulence: Turbulence::Laminar,
            corrections: Corrections::default(),
            heat: Heat::None,
            rubs_warm: false,
            drive: DVec3::ZERO,
            zones: Vec::new(),
            rotors: Vec::new(),
            substance: None,
            gases: None,
            age: false,
            burning: None,
            fed: None,
            shine: None,
        }
    }

    pub fn with(mut self, place: Place, condition: Condition) -> Case {
        self.conditions.push((place, condition));
        self
    }

    /// Does a fluid in it change with its temperature or its shear?
    pub(crate) fn fluid_changes(&self) -> bool {
        let mut all = self
            .others
            .iter()
            .map(|o| &o.changes)
            .chain([&self.changes]);
        all.any(|c| *c != Changes::default())
    }

    /// The condition that holds at a place, if one is named.
    pub fn condition(&self, place: Place) -> Option<&Condition> {
        (self.conditions.iter().rev())
            .find(|(p, _)| *p == place)
            .map(|(_, c)| c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heat {
    None,
    /// Carried by the flow, which does not feel it.
    Carried,
    /// Warm fluid rises: gravity in m/s², and the temperature at which the
    /// fluid has its density.
    Rising {
        gravity: DVec3,
        at: f64,
    },
}
