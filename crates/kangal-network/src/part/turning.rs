// SPDX-License-Identifier: AGPL-3.0-or-later
//! The machines: a map or a curve, and the shaft that turns it.

use super::{Acting, Ends, Through, Turn, BAR};
use crate::map::{CompressorMap, PumpCurve, TurbineMap};

/// A pump, or a fan: its pressure is small against that of the gas.
#[derive(Clone, Debug, PartialEq)]
pub struct PumpPart {
    pub curve: PumpCurve,
    pub turn: Turn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompressorPart {
    pub map: CompressorMap,
    pub turn: Turn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TurbinePart {
    pub map: TurbineMap,
    pub turn: Turn,
}

impl PumpPart {
    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let rho = at.density(0);
        let done = self.curve.at(flow / rho, act.speed.max(0.0));
        let torque = rho * done.torque;
        Through {
            balance: (at.p[0] + rho * done.gained - at.p[1]) / BAR,
            // All its work ends in the fluid: as pressure, and what is lost
            // as heat.
            heat: torque * act.speed.max(0.0),
            torque,
            ..plain
        }
    }
}

impl CompressorPart {
    pub(super) fn through(&self, at: &Ends, flow: f64, second: f64, act: &Acting) -> Through {
        let speed = act.speed.max(0.0);
        let inlet = self.map.corrected(&at.of[0], at.p[0], at.t[0], speed);
        let point = self.map.at(inlet.speed, second);
        let power = flow.max(0.0) * point.work * inlet.warmer;
        Through {
            // The column of gas in the machine is moved by the difference
            // of what it gives and what stands behind it, and the place on
            // the map follows its flow: only so can a flow that breaks down
            // be followed (E. M. Greitzer, *Surge and rotating stall in
            // axial flow compressors*, J. Eng. Power 98, 1976).
            balance: (point.ratio * at.p[0] - at.p[1]) / BAR,
            second: point.flow * inlet.flows - flow,
            heat: power,
            added: 0.0,
            made: 0.0,
            torque: power / speed.max(self.map.crawl()),
            stirred: 0.0,
        }
    }
}

impl TurbinePart {
    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let speed = act.speed.max(0.0);
        let inlet = self.map.corrected(&at.of[0], at.p[0], at.t[0], speed);
        let point = self.map.at(inlet.speed, at.p[0] / at.p[1]);
        let left = self.map.work_left(&at.of[0], at.p[0], at.t[0]);
        let torque = flow.max(0.0) * point.torque * inlet.warmer.sqrt() * left;
        Through {
            balance: point.flow * inlet.flows - flow,
            heat: -torque * speed,
            torque: -torque,
            ..plain
        }
    }
}
