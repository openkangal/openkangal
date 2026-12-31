// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of a cam as a curve from a table: the table holds the lift of
//! the follower over the angle of the cam, not points (docs/design/
//! table-curve.md, "A cam"; the outline itself: `kangal_motion::CamOutline`).

use super::{NumberTable, ReadError};
use crate::kinematics::time_table::{Between, TimeTable};
use glam::DVec3;
use kangal_motion::{CamOutline, CamShape, Follower};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// A cam told by what its follower is to do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CamLift {
    /// Angles of the cam, rising within a turn, and the lift there: radians
    /// and mm.
    pub rows: Vec<[f64; 2]>,
    #[serde(default)]
    pub between: Between,
    /// The radius where the lift is 0; parameter `BaseRadius`.
    pub base: f64,
    /// The radius of the roller; `None`: a flat plate runs on it. Parameter
    /// `RollerRadius`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roller: Option<f64>,
    /// How far beside the axis the roller goes up and down; parameter
    /// `Beside`.
    #[serde(default)]
    pub beside: f64,
    /// The cam turns clockwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clockwise: bool,
}

/// The outline of a cam that can be made, and what is to be said of it.
#[derive(Clone, Debug)]
pub struct CamMade {
    outline: CamOutline,
    pub shape: CamShape,
    /// How far the lift goes beyond its rows.
    pub beyond: f64,
    clockwise: bool,
}

impl CamMade {
    /// The point of the outline that touches the follower with the cam turned
    /// by `angle`; the follower stands above the origin, along the second axis.
    pub fn at(&self, angle: f64) -> [f64; 2] {
        let [x, y] = self.outline.at(angle);
        [if self.clockwise { -x } else { x }, y]
    }

    /// How far a plate has to reach to each side.
    pub fn reach(&self) -> f64 {
        self.outline.reach()
    }
}

/// Points of the outline a turn, and how near to a row one of them is left out
/// for it: the rows are points themselves, for the outline may bend otherwise
/// on their two sides.
const POINTS: usize = 720;
const NEAR: f64 = 0.2 * TAU / POINTS as f64;

impl CamLift {
    /// The table over one whole turn: the lift at its end is that of its
    /// beginning, whether the last row says so or not.
    fn turn(&self) -> Result<TimeTable, &'static str> {
        let (Some(first), Some(last)) = (self.rows.first(), self.rows.last()) else {
            return Err("err_cam_table");
        };
        let mut t = TimeTable {
            points: self.rows.clone(),
            between: self.between,
            again: true,
            over: None,
        };
        let over = last[0] - first[0] - TAU;
        if over > 1e-6 {
            return Err("err_cam_turn");
        }
        if over < -1e-6 {
            t.points.push([first[0] + TAU, first[1]]);
        }
        t.check().map_err(|why| match why {
            "err_kin_table_ends" => "err_cam_ends",
            "err_kin_table_order" => "err_cam_order",
            "err_kin_table_smooth" => "err_cam_smooth",
            _ => "err_cam_table",
        })?;
        Ok(t)
    }

    /// The outline; the i18n key of why there is none that gives this lift.
    pub fn made(&self) -> Result<CamMade, &'static str> {
        let table = self.turn()?;
        let follower = match self.roller {
            None => Follower::Flat,
            Some(radius) => Follower::Roller {
                radius,
                beside: self.beside,
            },
        };
        let outline =
            CamOutline::new(table.law()?, self.base, follower).map_err(|_| "err_cam_size")?;
        let shape = outline.shape();
        if shape.sharpest <= 0.0 {
            return Err(match self.roller {
                None => "err_cam_sharp",
                Some(_) => "err_cam_roller",
            });
        }
        Ok(CamMade {
            outline,
            shape,
            beyond: table.beyond(),
            clockwise: self.clockwise,
        })
    }

    /// Points of the closed outline, one turn round.
    pub(super) fn points(&self) -> Result<NumberTable, ReadError> {
        let cam = self.made().map_err(ReadError::Cam)?;
        let mut angles: Vec<f64> = self.rows.iter().map(|r| r[0].rem_euclid(TAU)).collect();
        angles.sort_by(f64::total_cmp);
        angles.dedup_by(|a, b| (*a - *b).abs() < NEAR);
        let near = |a: f64| {
            let apart = |r: &f64| {
                let d = (a - r).abs();
                d.min(TAU - d)
            };
            angles.iter().any(|r| apart(r) < NEAR)
        };
        let even = (0..POINTS).map(|k| TAU * k as f64 / POINTS as f64);
        let even: Vec<f64> = even.filter(|a| !near(*a)).collect();
        angles.extend(even);
        angles.sort_by(f64::total_cmp);
        let point = |a: &f64| {
            let [x, y] = cam.at(*a);
            DVec3::new(x, y, 0.0)
        };
        Ok(NumberTable {
            points: angles.iter().map(point).collect(),
            lines: Vec::new(),
            heads: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_curve::{curve_of, TableCurve};

    /// Known answers: methods, Q53.
    fn cam(between: Between, roller: Option<f64>) -> CamLift {
        let rows = [[0.0, 0.0], [120.0, 20.0], [180.0, 20.0], [300.0, 0.0]];
        CamLift {
            rows: rows.map(|[a, s]: [f64; 2]| [a.to_radians(), s]).to_vec(),
            between,
            base: 40.0,
            roller,
            beside: 0.0,
            clockwise: false,
        }
    }

    #[test]
    fn the_curve_keeps_to_the_outline_between_its_points() {
        for between in Between::ALL {
            let lift = cam(between, Some(8.0));
            let made = lift.made().unwrap();
            let def = TableCurve {
                cam: Some(lift),
                closed: true,
                ..Default::default()
            };
            let (curve, table) = curve_of(&def, None, [None; 2]).unwrap();
            assert!(table.points.len() >= 719, "{}", table.points.len());
            let (first, [from, to]) = &curve.pieces[0];
            assert_eq!(curve.pieces.len(), 1);
            let on: Vec<DVec3> = (0..=40_000)
                .map(|k| first.eval(from + (to - from) * f64::from(k) / 40_000.0))
                .collect();
            for k in 0..97 {
                let [x, y] = made.at(TAU * (f64::from(k) + 0.37) / 97.0);
                let p = DVec3::new(x, y, 0.0);
                let near = on.windows(2).map(|w| {
                    let way = w[1] - w[0];
                    let t = ((p - w[0]).dot(way) / way.length_squared()).clamp(0.0, 1.0);
                    (w[0] + way * t).distance(p)
                });
                let off = near.fold(f64::INFINITY, f64::min);
                assert!(off < 1e-3, "{between:?} {k}: {off}");
            }
        }
    }

    #[test]
    fn what_loses_lift_is_refused_and_a_clockwise_cam_is_the_mirror() {
        let flat = cam(Between::Rest, None);
        let made = flat.made().unwrap();
        assert!((made.shape.sharpest - 32.164731).abs() < 1e-4);
        assert!((made.reach() - 17.904931).abs() < 1e-4);
        let small = CamLift {
            base: 5.0,
            ..flat.clone()
        };
        assert_eq!(small.made().unwrap_err(), "err_cam_sharp");
        let other = CamLift {
            clockwise: true,
            ..flat
        };
        let (a, b) = (made.at(1.0), other.made().unwrap().at(1.0));
        assert_eq!([-a[0], a[1]], b);
    }
}
