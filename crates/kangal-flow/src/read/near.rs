// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nearest of many points, and a mean over the nearest few.

use crate::walls::Tree;
use glam::DVec3;

/// How many neighbours a mean is taken over.
const FEW: usize = 6;

pub(super) struct Near {
    points: Vec<DVec3>,
    tree: Tree,
}

impl Near {
    pub fn new(points: Vec<DVec3>) -> Near {
        let boxes: Vec<_> = points.iter().map(|p| (*p, *p)).collect();
        Near {
            tree: Tree::new(&boxes),
            points,
        }
    }

    pub fn nearest(&self, p: DVec3) -> Option<u32> {
        self.few(p, 1).first().map(|n| n.1)
    }

    pub fn point(&self, i: u32) -> DVec3 {
        self.points[i as usize]
    }

    /// Square of the distance and number of all points nearer than the root of `reach`, near to
    /// far.
    pub fn within(&self, p: DVec3, reach: f64) -> Vec<(f64, u32)> {
        let mut out: Vec<(f64, u32)> = Vec::new();
        self.tree.nearest(p, |i| {
            let d = (self.points[i as usize] - p).length_squared();
            if d < reach {
                out.push((d, i));
            }
            reach
        });
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out
    }

    /// Square of the distance and number of the nearest points, near to far.
    pub fn few(&self, p: DVec3, count: usize) -> Vec<(f64, u32)> {
        let mut out: Vec<(f64, u32)> = Vec::with_capacity(count + 1);
        self.tree.nearest(p, |i| {
            let d = (self.points[i as usize] - p).length_squared();
            let at = out.partition_point(|o| (o.0, o.1) < (d, i));
            out.insert(at, (d, i));
            out.truncate(count);
            if out.len() < count {
                f64::INFINITY
            } else {
                out[count - 1].0
            }
        });
        out
    }

    /// Weights of the nearest points, adding up to one: the nearer, the more.
    pub fn weights(&self, p: DVec3) -> Vec<(u32, f64)> {
        let few = self.few(p, FEW.min(self.points.len()));
        let Some(first) = few.first() else {
            return Vec::new();
        };
        let floor = 1e-12 * few[few.len() - 1].0 + f64::MIN_POSITIVE;
        if first.0 <= floor {
            return vec![(first.1, 1.0)];
        }
        let sum: f64 = few.iter().map(|n| 1.0 / n.0).sum();
        few.iter().map(|n| (n.1, 1.0 / n.0 / sum)).collect()
    }
}
