// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nearest of many points, by a grid of boxes.

use glam::{DVec3, IVec3};
use std::collections::HashMap;

pub(super) struct Near<'a> {
    points: &'a [DVec3],
    side: f64,
    boxes: HashMap<IVec3, Vec<u32>>,
}

/// Rings of boxes that are looked through before all points are.
const RINGS: i32 = 6;

impl<'a> Near<'a> {
    /// With boxes of `side`: a few points in each are best.
    pub fn new(points: &'a [DVec3], side: f64) -> Near<'a> {
        let mut boxes: HashMap<IVec3, Vec<u32>> = HashMap::new();
        for (k, p) in points.iter().enumerate() {
            boxes.entry(of(*p, side)).or_default().push(k as u32);
        }
        Near {
            points,
            side,
            boxes,
        }
    }

    /// The `count` points nearest to `p` with the squares of their distances,
    /// the nearest first.
    pub fn nearest(&self, p: DVec3, count: usize) -> Vec<(f64, u32)> {
        let middle = of(p, self.side);
        let mut found: Vec<(f64, u32)> = Vec::new();
        let away = |k: u32| (self.points[k as usize].distance_squared(p), k);
        let sort = |f: &mut Vec<(f64, u32)>| {
            f.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            f.truncate(count);
        };
        for ring in 0..=RINGS {
            for x in -ring..=ring {
                for y in -ring..=ring {
                    // Of the inner boxes only the shell is new.
                    let is_side = x.abs() == ring || y.abs() == ring;
                    let step = if is_side { 1 } else { (2 * ring).max(1) };
                    for z in (-ring..=ring).step_by(step as usize) {
                        let own = self.boxes.get(&(middle + IVec3::new(x, y, z)));
                        found.extend(own.into_iter().flatten().map(|k| away(*k)));
                    }
                }
            }
            sort(&mut found);
            // All nearer than this were seen.
            let seen = f64::from(ring) * self.side;
            if found.len() == count && found[count - 1].0 <= seen * seen {
                return found;
            }
        }
        found = (0..self.points.len() as u32).map(away).collect();
        sort(&mut found);
        found
    }
}

pub(super) fn of(p: DVec3, side: f64) -> IVec3 {
    (p / side).floor().as_ivec3()
}
