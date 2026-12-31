// SPDX-License-Identifier: AGPL-3.0-or-later
//! One row in a straight or conical ring: what most ask first of the flow from hub to tip.

use super::{Comes, Found, LeavesRow, Medium, Plan, Refused, Row, RowRead, Span, Station};
use super::{Place, StationRead};
use crate::duty::{fan_stage, Duty};
use crate::sizing::fan::deviation;
use crate::sizing::SizingError;
use crate::spec::{WheelKind, WheelSpec};
use glam::DVec2;
use std::f64::consts::{PI, TAU};

/// The part of the ring the layers at both walls take, before and behind the row (an estimate).
const LAYERS: [f64; 2] = [0.02, 0.04];

/// Metres, radians, rad/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OneRow {
    pub medium: Medium,
    /// kg/s
    pub flow: f64,
    pub comes: Comes,
    /// Radii of hub and tip before and behind the row.
    pub before: [f64; 2],
    pub behind: [f64; 2],
    /// Along the axis from one to the other.
    pub length: f64,
    pub row: Row,
}

/// The flow, and the numbers of the station in front of the row, of that behind it, and of the
/// row itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Through {
    pub found: Found,
    pub around: [StationRead; 2],
    pub row: RowRead,
}

impl Through {
    /// The places right before and behind the row.
    pub fn sides(&self) -> [&[Place]; 2] {
        [&self.found.places[2], &self.found.places[3]]
    }
}

impl OneRow {
    pub fn plan(&self) -> Plan {
        let height = (self.before[1] - self.before[0]).max(self.behind[1] - self.behind[0]);
        let apart = height.max(self.length);
        let at = |[hub, tip]: [f64; 2], z: f64, blocked: f64, after: Option<Row>| Station {
            hub: DVec2::new(hub, z),
            casing: DVec2::new(tip, z),
            blocked,
            after,
        };
        let (l, [thin, thick]) = (self.length, LAYERS);
        Plan {
            medium: self.medium,
            flow: self.flow,
            comes: self.comes,
            stations: vec![
                at(self.before, -2.0 * apart, thin, None),
                at(self.before, -apart, thin, None),
                at(self.before, 0.0, thin, None),
                at(self.behind, l, thick, Some(self.row)),
                at(self.behind, l + apart, thick, None),
                at(self.behind, l + 2.0 * apart, thick, None),
            ],
            lines: Plan::LINES,
            ends: None,
            tolerance: Plan::TOLERANCE,
            rounds: Plan::ROUNDS,
        }
    }

    pub fn solve(&self) -> Result<Through, Refused> {
        if !(self.length > 0.0) {
            return Err(Refused::BadInput("length of the row"));
        }
        let plan = self.plan();
        let found = super::solve(&plan)?;
        let stations = found.stations(&plan);
        let row = found.rows(&plan)[0];
        Ok(Through {
            around: [stations[2], stations[3]],
            row,
            found,
        })
    }
}

/// Why a wheel has no flow from hub to tip to show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotTold {
    /// Only for a fan.
    OtherKind,
    Duty(SizingError),
    Flow(Refused),
}

/// The flow through an axial fan as it is drawn now, at its duty: the fluid leaves by the
/// angles of the blades and Carter's rule. Losses are left out.
pub fn of_fan(duty: &Duty, spec: &WheelSpec) -> Result<Through, NotTold> {
    const M: f64 = 1e-3;
    if spec.kind != WheelKind::AxialFan {
        return Err(NotTold::OtherKind);
    }
    let speed = match duty.speed > 0.0 {
        true => duty.speed * PI / 30.0,
        false => fan_stage(duty, spec).map_err(NotTold::Duty)?.speed,
    };
    let radii = |hub: f64, tip: f64| [hub, tip].map(|d| 0.5 * d * M);
    let behind = radii(spec.back_hub, spec.back_tip);
    let blades = f64::from(spec.blades);
    let mut chord = 0.0;
    let leaves = [0, 1, 2].map(|k| {
        let x = 0.5 * k as f64;
        let radius = behind[0] + (behind[1] - behind[0]) * x;
        let (front, back) = (spec.front_angles[k], spec.back_angles[k]);
        let axial = (spec.chords[0] + (spec.chords[1] - spec.chords[0]) * x) * M;
        let long = axial / (0.5 * (front + back)).cos();
        if k == 1 {
            chord = long;
        }
        let solidity = long * blades / (TAU * radius);
        // `deviation` asks for the turning of the flow; here that of the blade is known.
        let of_one = deviation(1.0, solidity);
        -(back + of_one / (1.0 + of_one) * (front - back))
    });
    let own = OneRow {
        medium: Medium::Liquid(duty.density),
        flow: duty.flow / 3600.0 * duty.density,
        comes: Comes {
            pressure: 1e5,
            temperature: 288.15,
            whirl: [0.0; 3],
        },
        before: radii(spec.front_hub, spec.front_tip),
        behind,
        length: 0.5 * (spec.chords[0] + spec.chords[1]) * M,
        row: Row {
            speed,
            leaves: LeavesRow::Angle(leaves),
            loss: [0.0; 3],
            blades: spec.blades,
            chord,
        },
    };
    own.solve().map_err(NotTold::Flow)
}

/// A span as one number everywhere.
pub fn even(v: f64) -> Span {
    [v; 3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duty::size;

    /// A fan sized for the same work at every radius does it, a little less at its duty as
    /// nothing is lost here.
    #[test]
    fn a_sized_fan_does_its_work_from_hub_to_tip() {
        let duty = Duty::preset(WheelKind::AxialFan);
        let sized = size(&duty, &WheelSpec::preset(WheelKind::AxialFan)).unwrap();
        let t = of_fan(&duty, &sized.spec).unwrap();
        let rise = duty.density * t.row.work;
        // 140 Pa over an efficiency of 0.7 to 0.95, and the layers let the fluid go faster.
        assert!((100.0..230.0).contains(&rise), "{rise}");
        let [before, behind] = t.sides();
        let whirl = |k: usize| behind[k].around * behind[k].at.x;
        let last = behind.len() - 1;
        assert!(
            (whirl(0) / whirl(last) - 1.0).abs() < 0.35,
            "{} {}",
            whirl(0),
            whirl(last)
        );
        assert!(before.iter().chain(behind).all(|p| p.through > 0.0));
        assert_eq!(
            of_fan(&duty, &WheelSpec::preset(WheelKind::Pump)),
            Err(NotTold::OtherKind)
        );
    }
}
