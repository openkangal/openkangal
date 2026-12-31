// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fast the parts of a flow move. A motion that is told tells its speed as well: read from
//! the last places by the formula in time, and speeding up read from these speeds by the same
//! formula, the push of a start from rest would come out as 0.5, 2 and 0.75 times what it is in
//! the first steps.

use super::moving::{slope, Moves, MovingWalls, Way};
use crate::flow::wet_skin::Wet;
use crate::flow::PER_MM;
use glam::DVec3;
use kangal_flow::{DrawnSweep, Pose};
use std::f64::consts::TAU;

impl Way {
    /// How much farther a second, at the time `t`; `None`: nobody told.
    pub(super) fn speed(&self, t: f64) -> Option<f64> {
        let rows = match self {
            Way::Swings(far, often) => {
                let turns = TAU * often;
                return Some(far * turns * (turns * t).cos());
            }
            Way::Steady(rate) => return Some(*rate),
            Way::Pushed(_) => return None,
            Way::Told(rows) => rows,
        };
        let n = rows.partition_point(|r| r[0] <= t);
        let (Some(k), Some(b)) = (n.checked_sub(1), rows.get(n)) else {
            return Some(0.0);
        };
        let a = rows[k];
        let long = b[0] - a[0];
        let s = (t - a[0]) / long;
        // The slope of the cubic in `Way::at`.
        Some(
            6.0 * s * (1.0 - s) * (b[1] - a[1]) / long
                + slope(rows, k) * (1.0 - s) * (1.0 - 3.0 * s)
                + slope(rows, n) * s * (3.0 * s - 2.0),
        )
    }
}

/// Where the bodies stand in a step, and where they stood.
pub(super) struct Going<'a> {
    pub case: &'a MovingWalls<'a>,
    /// s, at the end of the step.
    pub at: f64,
    /// The poses the cells were made for, and those that are tried.
    pub made: &'a [Pose],
    pub now: &'a [Pose],
    /// The newest first.
    pub past: &'a [Vec<Pose>],
    /// Of the formula in time: `MovingFlow::weights`.
    pub weights: (f64, [f64; 2]),
}

impl Going<'_> {
    /// By the places at the last steps, m/s; `p`: on the body where the cells have it, m.
    fn by_places(&self, body: usize, p: DVec3) -> DVec3 {
        let (new, old) = self.weights;
        let drawn = self.made[body].drawn(p);
        let before = (self.past.iter().zip(old)).map(|(was, w)| was[body].place(drawn) * w);
        self.now[body].place(drawn) * new - before.sum::<DVec3>()
    }

    /// As told, or else by the places.
    pub fn speed(&self, body: usize, p: DVec3) -> DVec3 {
        let mover = self.case.movers.iter().find(|m| m.bodies.contains(&body));
        let Some(mover) = mover else {
            return DVec3::ZERO;
        };
        match (mover.course.speed(self.at), mover.moves) {
            (Some(rate), Moves::Along(way)) => way.normalize_or_zero() * (rate * PER_MM),
            (Some(rate), Moves::About(through, axis)) => {
                let axis = axis.normalize_or(DVec3::Z);
                (axis * rate).cross(p - through * PER_MM)
            }
            _ => self.by_places(body, p),
        }
    }

    /// What the skin the fluid touches sweeps; `whose`: the body of a triangle.
    pub fn sweeps(&self, skin: &[Wet], whose: &dyn Fn(&Wet) -> Option<usize>) -> Vec<DrawnSweep> {
        let one = |w: &Wet| {
            let body = whose(w)?;
            Some(DrawnSweep {
                cell: w.cell,
                by: -self.speed(body, w.at).dot(w.area),
                makes: -self.by_places(body, w.at).dot(w.area),
            })
        };
        skin.iter().filter_map(one).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_told_speed_is_the_slope_of_the_way() {
        let ways = [
            Way::Told(vec![[1.0, 0.0], [2.0, 5.0], [3.0, 8.0], [5.0, 1.0]]),
            Way::Swings(2.0, 0.25),
            Way::Steady(-3.0),
        ];
        for way in ways {
            for t in [0.5, 1.2, 1.9, 2.3, 2.95, 4.0, 5.5] {
                let step = 1e-6;
                let slope = (way.at(t + step) - way.at(t - step)) / (2.0 * step);
                let told = way.speed(t).unwrap();
                assert!((told - slope).abs() < 1e-6, "{way:?} {t}: {told} {slope}");
            }
        }
    }
}
