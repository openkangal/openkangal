// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of oil hydraulics: pumps and motors that move a volume with every turn, and valves
//! that keep a flow.

use super::{below_zero, not_above_zero, soft_root, Acting, Ends, Through, Turn};
use crate::curve::Curve;
use std::f64::consts::PI;

/// A pump, or a motor when the pressure falls through it.
#[derive(Clone, Debug, PartialEq)]
pub struct Geared {
    /// Moved with every turn, m³.
    pub volume: f64,
    /// Back through its gaps, m³/s for a pascal.
    pub leak: f64,
    /// What its rubbing takes, N·m.
    pub drag: f64,
    pub turn: Turn,
}

/// A valve that keeps a flow whatever the pressures.
#[derive(Clone, Debug, PartialEq)]
pub struct Metered {
    /// m³/s, fully open.
    pub flow: f64,
    /// How far it is opened over time, 0 to 1.
    pub opening: Curve,
    pub control: Option<usize>,
    /// The difference of pressure it needs to do so, Pa.
    pub least: f64,
}

impl Geared {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        below_zero(&[
            ("the volume of a turn", self.volume),
            ("the leak", self.leak),
            ("the drag", self.drag),
        ])
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        /// rad/s over which the rubbing turns round with the speed.
        const TURNS: f64 = 0.5;
        let gained = at.p[1] - at.p[0];
        let radian = self.volume / (2.0 * PI);
        let moved = radian * act.speed - self.leak * gained;
        let density = at.density(usize::from(moved < 0.0));
        let torque = radian * gained + self.drag * (act.speed / TURNS).tanh();
        Through {
            balance: density * moved - flow,
            // What the shaft gives, the pressure included.
            heat: torque * act.speed,
            torque,
            ..plain
        }
    }
}

impl Metered {
    pub(super) fn wrong(&self) -> Option<&'static str> {
        let open = self.opening.values().all(|v| (0.0..=1.0).contains(&v));
        not_above_zero(&[
            ("the flow", self.flow),
            ("the pressure it needs", self.least),
        ])
        .or_else(|| (!open).then_some("the opening"))
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let part = soft_root((at.p[0] - at.p[1]) / self.least, 1e-4).clamp(-1.0, 1.0);
        // Closed it still lets a trace through, or no pressure would settle behind it.
        let open = (self.opening.at(act.time) * act.signal).clamp(1e-7, 1.0);
        let density = at.density(usize::from(part < 0.0));
        Through {
            balance: density * self.flow * open * part - flow,
            ..plain
        }
    }
}
