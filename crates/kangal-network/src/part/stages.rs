// SPDX-License-Identifier: AGPL-3.0-or-later
//! Machines known by what they swallow and how well they work: the compressor of a cooling
//! plant, which moves a volume with every turn, and a steam turbine as one nozzle and one
//! wheel. Both take the ideal work from the entropy of the fluid, also of one that boils.

use super::{below_zero, not_above_zero, wet, Acting, Ends, Through, Turn};
use crate::curve::Curve;
use crate::substance::Substance;
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct Displacer {
    /// Swept with every turn, m³.
    pub volume: f64,
    /// The part of it that is filled, by the pressure behind over that before.
    pub filled: Curve,
    /// Ideal work over real work, by the same ratio.
    pub efficiency: Curve,
    pub turn: Turn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expander {
    /// Of its nozzles, their losses counted, m².
    pub area: f64,
    /// Work over ideal work at the speed it is made for, rad/s.
    pub efficiency: f64,
    pub speed: f64,
    pub turn: Turn,
}

/// J/kg that expanding or pressing `at.of[0]` to the pressure of the second end takes
/// without losses; below zero when it gives work.
pub(crate) fn ideal(at: &Ends) -> f64 {
    let ([p, to], t, of) = (at.p, at.t[0], &at.of[0]);
    match of {
        Substance::Gas(_) => {
            let gamma = of.gamma(t);
            of.cp(t) * t * ((to / p).powf((gamma - 1.0) / gamma) - 1.0)
        }
        Substance::Liquid(_) => (to - p) / of.density(p, t),
        Substance::Real(r) => {
            let s = &r.at;
            s.fluid.at_entropy(to, s.entropy).enthalpy - s.enthalpy
        }
    }
}

impl Displacer {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        let parts = |c: &Curve| c.values().all(|v| v > 0.0 && v <= 1.0);
        not_above_zero(&[("the volume of a turn", self.volume)])
            .or_else(|| (!parts(&self.filled)).then_some("the part of the volume filled"))
            .or_else(|| (!parts(&self.efficiency)).then_some("the efficiency"))
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let ratio = at.p[1] / at.p[0];
        let speed = act.speed.max(0.0);
        // kg for a radian.
        let moved = at.density(0) * self.volume / (2.0 * PI) * self.filled.at(ratio);
        let work = ideal(at).max(0.0) / self.efficiency.at(ratio);
        let torque = moved * work;
        Through {
            balance: moved * speed - flow,
            heat: torque * speed,
            torque,
            ..plain
        }
    }
}

impl Expander {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        let sound = self.efficiency > 0.0 && self.efficiency <= 1.0;
        not_above_zero(&[("the speed it is made for", self.speed)])
            .or_else(|| below_zero(&[("the area", self.area)]))
            .or_else(|| (!sound).then_some("the efficiency"))
    }

    /// kg/s through it.
    fn swallows(&self, at: &Ends) -> f64 {
        self.area
            * match &at.of[0] {
                Substance::Real(_) => wet::per_area(at, false),
                _ => super::restriction::per_area(at),
            }
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let speed = act.speed.max(0.0);
        let gives = (-ideal(at)).max(0.0) * flow.max(0.0);
        // The wheel of one stage: its torque falls straight with the speed, and at the
        // speed it is made for it does its best.
        let torque = gives * self.efficiency / self.speed * (2.0 - speed / self.speed);
        Through {
            balance: self.swallows(at) - flow,
            heat: -torque * speed,
            torque: -torque,
            ..plain
        }
    }
}
