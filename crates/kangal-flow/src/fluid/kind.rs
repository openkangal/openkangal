// SPDX-License-Identifier: AGPL-3.0-or-later
//! One fluid with all that changes of it.

use super::{OverTemperature, Shear};
use crate::{Case, FlowError, Fluid, Heat, Place, Turbulence};
use std::sync::Arc;

/// Does the density follow the temperature too? Not the pressure of the flow: this is for
/// flows well below the speed of sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Swells {
    /// It stays that of [`Fluid::density`]; warm fluid may still rise by its expansion.
    #[default]
    No,
    /// A liquid. In a room without openings what it grows by goes somewhere.
    Liquid,
    /// A gas. In a room without openings its mass stays, and the pressure of the room
    /// follows.
    Gas,
}

/// What becomes of a law over the shear at another temperature, where the viscosity of the
/// table is `a` times that of the case.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shifts {
    /// `a` times as thick at every rate: solutions and slurries, whose liquid thins with
    /// warmth and whose shape of the law stays.
    #[default]
    Viscosity,
    /// `a` times as thick at the rate `a` times as fast: melts, which begin to thin later
    /// when they are warm. A yield stress stays what it is.
    Rate,
}

/// How a fluid changes; [`Fluid`] holds its values at the temperature of the case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// Only with heat.
    pub warmth: Option<Arc<OverTemperature>>,
    /// Only with `warmth`.
    pub swells: Swells,
    /// Its viscosity; with `warmth` this is the law at the temperature of the case, and
    /// `shifts` says what warmth makes of it. Only of laminar steady flows.
    pub shear: Option<Shear>,
    pub shifts: Shifts,
}

/// Another fluid, kept apart from the first by walls.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    /// It fills the rooms these places belong to.
    pub at: Vec<Place>,
    pub fluid: Fluid,
    pub changes: Changes,
}

/// A fluid as the solver asks for it.
#[derive(Clone, Debug)]
pub(crate) struct Kind {
    pub fluid: Fluid,
    pub changes: Changes,
    /// Viscosity of the table at the temperature of the case, over which it is told.
    base: f64,
}

impl Kind {
    pub fn new(fluid: Fluid, changes: Changes) -> Kind {
        Kind {
            fluid,
            changes,
            base: fluid.viscosity,
        }
    }

    pub fn is_warm(&self) -> bool {
        self.changes.warmth.is_some()
    }

    pub fn swells(&self) -> bool {
        self.is_warm() && self.changes.swells != Swells::No
    }

    pub fn density(&self, t: f64) -> f64 {
        match &self.changes.warmth {
            Some(w) if self.swells() => w.density(t),
            _ => self.fluid.density,
        }
    }

    /// By how much it swells with its temperature there, 1/K.
    pub fn swelling(&self, t: f64) -> f64 {
        match self.swells() {
            true => (self.density(t - 0.5) - self.density(t + 0.5)) / self.density(t),
            false => self.fluid.expansion,
        }
    }

    /// Not sheared.
    pub fn viscosity(&self, t: f64) -> f64 {
        (self.changes.warmth.as_ref()).map_or(self.fluid.viscosity, |w| w.viscosity(t))
    }

    /// Sheared at `rate`, 1/s.
    pub fn sheared(&self, t: f64, rate: f64) -> f64 {
        match &self.changes.shear {
            Some(law) => {
                let a = self.viscosity(t) / self.base;
                match self.changes.shifts {
                    Shifts::Viscosity => a * law.viscosity(rate),
                    Shifts::Rate => a * law.viscosity(a * rate),
                }
            }
            None => self.viscosity(t),
        }
    }

    pub fn conductivity(&self, t: f64) -> f64 {
        (self.changes.warmth.as_ref()).map_or(self.fluid.conductivity, |w| w.conductivity(t))
    }

    pub fn heat_capacity(&self, t: f64) -> f64 {
        (self.changes.warmth.as_ref()).map_or(self.fluid.heat_capacity, |w| w.heat_capacity(t))
    }

    /// The heat between two temperatures over their difference.
    pub fn mean_capacity(&self, a: f64, b: f64) -> f64 {
        (self.changes.warmth.as_ref()).map_or(self.fluid.heat_capacity, |w| w.mean_capacity(a, b))
    }

    /// J/kg, from the zero of the scale.
    pub fn enthalpy(&self, t: f64) -> f64 {
        (self.changes.warmth.as_ref()).map_or(self.fluid.heat_capacity * t, |w| w.enthalpy(t))
    }

    /// Refuses what cannot be, by name.
    pub fn check(&self, case: &Case) -> Result<(), FlowError> {
        let bad = |why| Err(FlowError::BadInput(why));
        let c = &self.changes;
        if c.warmth.is_some() && case.heat == Heat::None {
            return bad("a fluid that follows its temperature in a flow without heat");
        }
        if c.swells != Swells::No && c.warmth.is_none() {
            return bad("a density that follows the temperature without values over it");
        }
        if let Some(law) = &c.shear {
            if !law.is_usable() {
                return bad("the law of the viscosity over the shear");
            }
            if case.turbulence != Turbulence::Laminar {
                return bad("a liquid that thins or thickens in a turbulent flow");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A melt that is half as thick at rest has, at twice the rate, the stress it had
    /// before; a solution has half of it at the same rate.
    #[test]
    fn warmth_shifts_a_law_by_its_kind() {
        let law = Shear::Between {
            rest: 1000.0,
            fast: 0.0,
            time: 0.05,
            exponent: 0.3,
        };
        let cold = Fluid {
            density: 1000.0,
            viscosity: 1000.0,
            conductivity: 0.2,
            heat_capacity: 2000.0,
            expansion: 0.0,
        };
        let of = |t: f64| Fluid {
            viscosity: 1000.0 * (-t / 10.0).exp2(),
            ..cold
        };
        let kind = |shifts| {
            Kind::new(
                cold,
                Changes {
                    warmth: OverTemperature::new([0.0, 100.0], 100, of).map(Arc::new),
                    swells: Swells::No,
                    shear: Some(law),
                    shifts,
                },
            )
        };
        let (melt, solved) = (kind(Shifts::Rate), kind(Shifts::Viscosity));
        for rate in [0.1, 20.0, 3000.0] {
            let before = law.viscosity(rate) * rate;
            let after = melt.sheared(10.0, 2.0 * rate) * 2.0 * rate;
            assert!((after / before - 1.0).abs() < 1e-9, "{rate}: {after}");
            let after = solved.sheared(10.0, rate) * rate;
            assert!((after / before - 0.5).abs() < 1e-9, "{rate}: {after}");
        }
    }
}
