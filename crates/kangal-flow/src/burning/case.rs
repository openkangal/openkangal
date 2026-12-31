// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is asked for of a flow that burns.

use super::blend::{Blend, Parts};
use crate::{Case, Changes, Condition, FlowError, Rule, Velocity, WallHeat};
use glam::DVec3;
use kangal_burn::{reactions, Fuel, Steps};

/// A flow of air and a gaseous fuel that burns in it, slow beside sound: its density
/// follows from what it is made of and from its temperature.
///
/// What enters says by [`Entering::substance`](crate::Entering) how much of it is the
/// stream of fuel: 1 for the fuel alone, between for fuel already mixed with air. All
/// fuel enters unburnt. `Case::heat` and the fluid's own density play no part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burning {
    pub fuel: Fuel,
    /// Nitrogen in the stream of fuel, as a part of its mass.
    pub idle: f64,
    /// Oxygen in the air by amount.
    pub oxygen: f64,
    /// Of the room, absolute, Pa.
    pub pressure: f64,
    /// What is added to the temperatures of the case to count from the absolute zero:
    /// 273.15 for a case in °C.
    pub zero: f64,
    /// m/s²; hot gas rises against it.
    pub gravity: DVec3,
    /// How fast the gases react once they are mixed, by one or two steps; `None`: at
    /// once. With it a flame can go out.
    pub steps: Option<Steps>,
    /// How much light the walls take up, 0 to 1; `None`: hot gas gives off no light.
    pub shine: Option<f64>,
}

impl Burning {
    /// In dry air at 1 atm, as fast as the gases mix, without light.
    pub fn new(fuel: Fuel) -> Burning {
        Burning {
            fuel,
            idle: 0.0,
            oxygen: 0.21,
            pressure: 101_325.0,
            zero: 0.0,
            gravity: DVec3::ZERO,
            steps: None,
            shine: None,
        }
    }

    /// Of gas that enters with this temperature of the case, unburnt, kg/m³. `stream`: the
    /// part that is the stream of fuel.
    pub fn density(&self, stream: f64, temperature: f64) -> f64 {
        let blend = Blend::new(self);
        let parts = Parts {
            stream,
            unburnt: blend.supplied(stream),
            monoxide: 0.0,
        };
        (blend.mixture(&parts)).density(temperature + self.zero, self.pressure)
    }

    /// Refuses what makes no sense or is not computed, each with its name.
    pub(crate) fn check(&self, case: &Case, in_time: bool) -> Result<(), FlowError> {
        let lowest = self.fuel.gas().lowest().max(200.0);
        let warm = |t: f64| (lowest..3000.0).contains(&(t + self.zero));
        let mut warm_all = true;
        let mut leaves = false;
        for (_, c) in &case.conditions {
            match c {
                Condition::Velocity(v, e) => {
                    leaves |= matches!(v, Velocity::Normal(v) if *v < 0.0);
                    warm_all &= warm(e.temperature);
                }
                Condition::VolumeFlow(q, e) => {
                    leaves |= *q < 0.0;
                    warm_all &= warm(e.temperature);
                }
                Condition::Pressure(_, e)
                | Condition::PressureBy(_, e)
                | Condition::OpenAir(_, e)
                | Condition::MeanPressure(_, e)
                | Condition::Grille { entering: e, .. } => {
                    warm_all &= warm(e.temperature);
                }
                Condition::Wall(w) => {
                    if let WallHeat::Temperature(t) | WallHeat::Film(_, t) = w.heat {
                        warm_all &= warm(t);
                    }
                }
                Condition::Symmetry => {}
            }
        }
        for (good, name) in [
            ((0.0..1.0).contains(&self.idle), "the nitrogen in the fuel"),
            (
                self.oxygen > 0.0 && self.oxygen <= 1.0,
                "the oxygen in the air",
            ),
            (
                self.pressure > 0.0 && self.pressure.is_finite(),
                "the pressure of the room",
            ),
            (
                self.shine.is_none_or(|e| e > 0.0 && e <= 1.0),
                "how much light the walls take up",
            ),
            (
                self.steps.is_none_or(|s| reactions(self.fuel, s).is_some()),
                "how fast it burns: no rates are known for this fuel by these steps",
            ),
            (
                warm_all,
                "a temperature: the gases are known from 200 K, kerosene from 273 K, to 3000 K",
            ),
            (
                !leaves,
                "a known flow out of a room in which gas burns: let it out at a known pressure",
            ),
            (!in_time, "steps in time of a flow that burns"),
            (
                case.substance.is_none(),
                "a further substance in a flow that burns",
            ),
            (
                !(case.zones.iter()).any(|z| matches!(z.rule, Rule::Heated(_))),
                "a zone that makes heat in a flow that burns",
            ),
            (
                case.solid.is_none() && case.bodies.is_none(),
                "a solid beside a flow that burns",
            ),
            (
                case.changes == Changes::default() && case.others.is_empty() && !case.rubs_warm,
                "another fluid than air, or friction heat, in a flow that burns",
            ),
        ] {
            if !good {
                return Err(FlowError::BadInput(name));
            }
        }
        Ok(())
    }
}
