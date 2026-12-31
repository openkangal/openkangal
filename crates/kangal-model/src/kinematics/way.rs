// SPDX-License-Identifier: AGPL-3.0-or-later
//! The path of a trace as a curve for a part, and the borders of the slot a
//! round pin needs along it (docs/design/kinematics.md "Trace").

use crate::table_curve::{TableCurve, TableWay};
use glam::DVec3;
use kangal_kernel::point_curve::{point_curve, PointCurve};
use std::fmt::Write;

/// Two places nearer than this are the same, mm.
const SAME: f64 = 1e-4;
/// A path that leaves its plane by less lies in it, mm.
const FLAT: f64 = 0.01;
/// The borders are told by so many points for each of the path.
const FINER: usize = 2;
/// The most points of a border.
const MOST: usize = 4000;

/// One way along a path, without what it runs over again.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub points: Vec<DVec3>,
    pub closed: bool,
    /// The path goes on: round again, or back on itself.
    pub more: bool,
}

/// The way along `path` that says all of it once: a loop until it is back
/// where it began, else the longest piece in which it does not turn back.
pub fn once(path: &[DVec3]) -> Way {
    let mut at: Vec<DVec3> = Vec::new();
    for p in path {
        if at.last().is_none_or(|l| l.distance(*p) > SAME) {
            at.push(*p);
        }
    }
    let back = |i: usize| (at[i] - at[i - 1]).dot(at[i + 1] - at[i]) < 0.0;
    let turns = (1..at.len().saturating_sub(1)).find(|i| back(*i));
    // As a loop, it passes its beginning the way it left.
    let home = (3..at.len()).find(|k| at[*k].distance(at[0]) <= SAME);
    if let Some(k) = home.filter(|k| turns.is_none_or(|t| t >= *k)) {
        let along = (at[k] - at[k - 1]).dot(at[1] - at[0]) > 0.0;
        if along {
            return Way {
                points: at[..k].to_vec(),
                closed: true,
                more: k + 1 < at.len(),
            };
        }
    }
    let mut cuts = vec![0];
    cuts.extend((1..at.len().saturating_sub(1)).filter(|i| back(*i)));
    cuts.push(at.len().saturating_sub(1));
    let long = |w: &[usize]| -> f64 {
        let own = &at[w[0]..=w[1]];
        own.windows(2).map(|p| p[0].distance(p[1])).sum()
    };
    let best = cuts
        .windows(2)
        .filter(|w| w[1] < at.len())
        .max_by(|a, b| long(a).total_cmp(&long(b)));
    let points = best.map_or_else(|| at.clone(), |w| at[w[0]..=w[1]].to_vec());
    Way {
        more: points.len() < at.len(),
        points,
        closed: false,
    }
}

impl Way {
    /// The curve feature through its points.
    pub fn curve(&self) -> TableCurve {
        curve(&self.points, self.closed)
    }

    /// The normal of the plane it lies in; an error when it lies in none, or
    /// in many for it is straight.
    fn normal(&self) -> Result<DVec3, &'static str> {
        const STRAIGHT: &str = "err_kin_slot_straight";
        let first = *self.points.first().ok_or(STRAIGHT)?;
        let far = |f: &dyn Fn(DVec3) -> f64| {
            let all = self.points.iter().map(|p| *p - first);
            all.max_by(|a, b| f(*a).total_cmp(&f(*b)))
        };
        let along = far(&|v| v.length()).ok_or(STRAIGHT)?;
        let along = along.try_normalize().ok_or(STRAIGHT)?;
        let across = far(&|v| v.cross(along).length()).ok_or(STRAIGHT)?;
        let normal = along.cross(across);
        if normal.length() < FLAT {
            return Err(STRAIGHT);
        }
        let normal = normal.normalize();
        let off = |p: &DVec3| (*p - first).dot(normal).abs();
        if self.points.iter().any(|p| off(p) > FLAT) {
            return Err("err_kin_slot_bent");
        }
        Ok(normal)
    }

    /// The two borders of the slot in which a pin of radius `radius` goes along
    /// it. An error where the pin is wider than the way bends: a border would
    /// turn back on itself.
    pub fn slot(&self, radius: f64) -> Result<[TableCurve; 2], &'static str> {
        const FAILED: &str = "err_kin_slot_failed";
        if !(radius.is_finite() && radius > 0.0) {
            return Err("err_kin_slot_pin");
        }
        let normal = self.normal()?;
        let how = PointCurve {
            closed: self.closed,
            ..PointCurve::default()
        };
        let made = point_curve(&self.points, &how).map_err(|_| FAILED)?;
        let [(line, [from, to])] = &made.pieces[..] else {
            return Err(FAILED);
        };
        let (from, long) = (*from, to - from);
        let count = (FINER * self.points.len()).min(MOST);
        // The way and the way across it at the part `s` of the curve.
        let hair = 1e-6;
        let place = |s: f64| {
            let near = |s: f64| line.eval(from + long * s.clamp(0.0, 1.0));
            let ahead = near(s + hair) - near(s - hair);
            Some((near(s), ahead.cross(normal).try_normalize()?))
        };
        let border = |side: f64| {
            let last = if self.closed { count } else { count + 1 };
            let at = |k: usize| place(k as f64 / count as f64);
            let places: Option<Vec<_>> = (0..last).map(at).collect();
            let places = places.ok_or(FAILED)?;
            let out: Vec<DVec3> = (places.iter())
                .map(|(p, across)| *p + *across * (side * radius))
                .collect();
            let steps = if self.closed { last } else { last - 1 };
            let forward = (0..steps).all(|k| {
                let n = (k + 1) % last;
                (out[n] - out[k]).dot(places[n].0 - places[k].0) > 0.0
            });
            match forward {
                true => Ok(curve(&out, self.closed)),
                false => Err("err_kin_slot_wide"),
            }
        };
        Ok([border(1.0)?, border(-1.0)?])
    }
}

/// `points` as the text of a table, in the axes of the part.
fn curve(points: &[DVec3], closed: bool) -> TableCurve {
    let mut text = String::from("x,y,z\n");
    for p in points {
        // Writing into a text does not fail.
        let _ = writeln!(text, "{:.9},{:.9},{:.9}", p.x, p.y, p.z);
    }
    TableCurve {
        text,
        way: TableWay::Through,
        closed,
        ..TableCurve::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn ellipse(turns: f64, count: usize) -> Vec<DVec3> {
        let at = |k: usize| {
            let a = turns * TAU * k as f64 / count as f64;
            DVec3::new(40.0 * a.cos(), 30.0 * a.sin(), 7.0)
        };
        (0..=count).map(at).collect()
    }

    /// A pin of radius 5 on an ellipse of 40 and 30 (methods, Q53): the slot
    /// crosses the long axis at 35 and 45. Its least bend there is
    /// 30^2 / 40 = 22.5: a pin of 23 does not go round.
    #[test]
    fn a_slot_lies_a_pins_radius_beside_the_way() {
        let way = once(&ellipse(2.0, 240));
        assert_eq!((way.points.len(), way.closed, way.more), (120, true, true));
        let borders = way.slot(5.0).unwrap();
        let mut reach: Vec<f64> = borders
            .iter()
            .map(|b| {
                let points = b.points().unwrap().points;
                assert_eq!(points.len(), 240);
                points.iter().map(|p| p.x).fold(0.0, f64::max)
            })
            .collect();
        reach.sort_by(f64::total_cmp);
        assert!((reach[0] - 35.0).abs() < 1e-3, "{reach:?}");
        assert!((reach[1] - 45.0).abs() < 1e-3, "{reach:?}");
        assert_eq!(way.slot(23.0).unwrap_err(), "err_kin_slot_wide");
        assert_eq!(way.slot(0.0).unwrap_err(), "err_kin_slot_pin");
    }

    #[test]
    fn a_way_to_and_fro_is_told_once() {
        let there: Vec<DVec3> = (0..=20).map(|k| DVec3::X * f64::from(k)).collect();
        let mut path = there.clone();
        path.extend(there.iter().rev().skip(1));
        let way = once(&path);
        assert_eq!((way.points.len(), way.closed, way.more), (21, false, true));
        assert_eq!(way.slot(1.0).unwrap_err(), "err_kin_slot_straight");
        assert_eq!(way.curve().points().unwrap().points.len(), 21);
        // A point that stands still has no way.
        assert_eq!(once(&[DVec3::ONE; 5]).points.len(), 1);
    }

    #[test]
    fn a_way_out_of_its_plane_has_no_slot() {
        let bent: Vec<DVec3> = ellipse(0.5, 40)
            .iter()
            .enumerate()
            .map(|(k, p)| *p + DVec3::Z * k as f64)
            .collect();
        assert_eq!(once(&bent).slot(2.0).unwrap_err(), "err_kin_slot_bent");
    }
}
