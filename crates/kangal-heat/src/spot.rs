// SPDX-License-Identifier: AGPL-3.0-or-later
//! A spot of heat that moves over faces, as of a flame, a beam or an arc.
//! Design: `docs/design/heat.md`, "Moving heat".

use crate::curve::{Amount, Moment};
use crate::vec3::{add, dot, norm, sub, V3};
use std::f64::consts::PI;

/// Heat that is densest in the middle of a spot and falls off as a bell:
/// 86 % of it lies within `radius`.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// What the surface takes in, mW.
    pub power: Amount,
    /// Where the middle is, as time and place; straight between them, at
    /// rest before the first and after the last. The times rise.
    pub path: Vec<(f64, [f64; 3])>,
    /// mm
    pub radius: f64,
}

impl Spot {
    pub(crate) fn is_usable(&self) -> bool {
        let place = |p: &(f64, V3)| p.0.is_finite() && p.1.iter().all(|v| v.is_finite());
        self.power.is_usable()
            && self.radius > 0.0
            && self.radius.is_finite()
            && !self.path.is_empty()
            && self.path.iter().all(place)
            && self.path.windows(2).all(|w| w[1].0 > w[0].0)
    }

    pub(crate) fn middle(&self, time: f64) -> V3 {
        let after = self.path.partition_point(|p| p.0 <= time);
        let Some(before) = after.checked_sub(1) else {
            return self.path[0].1;
        };
        let (from, mut p) = self.path[before];
        if let Some((to, q)) = self.path.get(after) {
            let way = sub(*q, p);
            add(&mut p, (time - from) / (to - from), way);
        }
        p
    }

    /// mW/mm² at `p`.
    pub(crate) fn flux(&self, moment: Moment, p: V3) -> f64 {
        let d = sub(p, self.middle(moment.time()));
        let r2 = self.radius * self.radius;
        self.power.at(moment) * 2.0 / (PI * r2) * (-2.0 * dot(d, d) / r2).exp()
    }

    /// The time in which it moves by a part of its radius, at its fastest.
    pub(crate) fn step(&self) -> f64 {
        let speed = |w: &[(f64, V3)]| norm(sub(w[1].1, w[0].1)) / (w[1].0 - w[0].0);
        let fastest = self.path.windows(2).map(speed).fold(0.0, f64::max);
        0.5 * self.radius / fastest.max(f64::MIN_POSITIVE)
    }
}
