// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of a blade's foot or head on its wall, developed: the angle
//! about the axis over the parameter of the wall's line.

use super::patches::Patches;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// Levels of the wall's parameter at which neighbours are compared.
const LEVELS: usize = 200;
const SAMPLES: usize = 24;

/// Points `(parameter of the wall, angle)`, the angle running on.
pub struct Outline(Vec<DVec2>);

impl Patches {
    /// The outline on the hub, or on the outer wall.
    pub fn outline(&self, outer: bool) -> Outline {
        let (band, v) = if outer {
            (self.bands.len() - 1, 1.0)
        } else {
            (0, 0.0)
        };
        let line = &self.lines[usize::from(outer)];
        let mut out: Vec<DVec2> = Vec::new();
        for f in &self.faces {
            for i in 0..=SAMPLES {
                let p: DVec3 = f[band].eval(DVec2::new(i as f64 / SAMPLES as f64, v));
                let q = DVec2::new(p.truncate().length(), p.z);
                let near = out.last().map(|l| l.x);
                let t = near.map_or_else(|| line.closest(q), |t| line.closest_from(q, t));
                let mut angle = p.y.atan2(p.x);
                if let Some(last) = out.last() {
                    angle = last.y + (angle - last.y + PI).rem_euclid(TAU) - PI;
                }
                out.push(DVec2::new(t, angle));
            }
        }
        Outline(out)
    }
}

impl Outline {
    /// Smallest and largest angle at the level `t`.
    pub fn span(&self, t: f64) -> Option<[f64; 2]> {
        let mut out = [f64::INFINITY, f64::NEG_INFINITY];
        let n = self.0.len();
        for i in 0..n {
            let (a, b) = (self.0[i], self.0[(i + 1) % n]);
            if (a.x - t) * (b.x - t) <= 0.0 && a.x != b.x {
                let y = a.y + (b.y - a.y) * (t - a.x) / (b.x - a.x);
                out = [out[0].min(y), out[1].max(y)];
            }
        }
        (out[0] <= out[1]).then_some(out)
    }

    /// The smallest and the largest level.
    pub fn range(&self) -> [f64; 2] {
        self.0
            .iter()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| {
                [r[0].min(p.x), r[1].max(p.x)]
            })
    }

    /// Whether `next`, turned on by `step`, leaves a gap behind this one.
    pub fn clears(&self, next: &Outline, step: f64) -> bool {
        // The angles of both start in the same turn or a turn apart.
        let (a, b) = (self.range(), next.range());
        let (lo, hi) = (a[0].max(b[0]), a[1].min(b[1]));
        (1..LEVELS).all(|k| {
            let t = lo + (hi - lo) * k as f64 / LEVELS as f64;
            match (self.span(t), next.span(t)) {
                (Some(x), Some(y)) => y[0] + step > x[1] + 1e-6,
                _ => true,
            }
        })
    }
}
