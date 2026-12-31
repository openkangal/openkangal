// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of the fluids and bodies of a case is more than one set of even values.

use crate::structure::BodyFace;
use kangal_flow::{Changes, Fluid, OverTemperature, Solid, Swells};
use std::sync::Arc;

/// How the fluids of a case change, and which others there are. Temperatures in °C.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matter {
    pub changes: Changes,
    pub others: Vec<OtherFluid>,
    /// What friction costs warms the fluid.
    pub rubs_warm: bool,
    /// The values over the temperature where they are known but not computed with: to tell
    /// how much that matters.
    pub known: Option<Arc<OverTemperature>>,
    /// Of a liquid.
    pub boils: Option<Boils>,
}

/// Where a liquid begins to boil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boils {
    /// Its vapour pressure at the temperature of the case, Pa absolute; `None`: not known,
    /// and only a pressure below nothing is told.
    pub below: Option<f64>,
    /// The pressure from which those of the case count, Pa absolute.
    pub around: f64,
}

/// A fluid that walls keep apart from the one of the case.
#[derive(Clone, Debug, PartialEq)]
pub struct OtherFluid {
    /// As the document names it.
    pub name: String,
    /// Any walls or ends of the passages it fills.
    pub faces: Vec<BodyFace>,
    pub fluid: Fluid,
    pub changes: Changes,
}

impl Matter {
    /// Nothing but even values of one fluid?
    pub fn is_even(&self) -> bool {
        self.changes == Changes::default() && self.others.is_empty() && !self.rubs_warm
    }
}

/// A fluid by its number in a case, the first being that of the case.
#[derive(Clone, Copy)]
pub(in crate::flow) struct OneFluid<'a> {
    pub fluid: &'a Fluid,
    pub changes: &'a Changes,
}

impl OneFluid<'_> {
    /// kg/m³ of what enters at so many °C.
    pub fn density(&self, celsius: f64) -> f64 {
        match &self.changes.warmth {
            Some(w) if self.swells() => w.density(celsius),
            _ => self.fluid.density,
        }
    }

    pub fn swells(&self) -> bool {
        self.changes.swells != Swells::No
    }

    /// Pa s, sheared at so many 1/s.
    pub fn viscosity(&self, rate: f64) -> f64 {
        (self.changes.shear).map_or(self.fluid.viscosity, |law| law.viscosity(rate))
    }

    /// Of a plain liquid with the same loss in a round bore, where 8 speed / bore is `rate`.
    pub fn as_plain(&self, rate: f64) -> f64 {
        (self.changes.shear).map_or(self.fluid.viscosity, |law| law.as_plain(rate))
    }
}

/// The bodies that heat runs through.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InBodies {
    /// In the order of the bodies of the case.
    pub bodies: Vec<BodyMatter>,
    pub between: Vec<Between>,
    /// Heat, W, made evenly in these bodies together; without any, in all.
    pub made: Vec<(Vec<usize>, f64)>,
    /// Over time: how warm they are at the start, °C; `None`: as the steady flow makes
    /// them, or from rest as warm as the fluid.
    pub begins: Option<f64>,
}

/// What a body is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyMatter {
    /// Its source is not looked at: see [`InBodies::made`].
    pub solid: Solid,
    /// Conductivity and heat capacity over the temperature, °C.
    pub warms: Option<Arc<OverTemperature>>,
}

/// What holds the heat up where two bodies touch, m² K/W. Bodies nothing is said of
/// have one temperature there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Between {
    pub bodies: [usize; 2],
    pub resists: f64,
}
