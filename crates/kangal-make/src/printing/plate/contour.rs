// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers at the points of a flat grid, and the lines along which they are
//! 0 ("marching squares"): what is above 0 lies on the left of a line, so
//! outer borders run counter-clockwise and holes clockwise.

use glam::DVec2;
use std::collections::HashMap;

pub(super) struct Field {
    /// The first point.
    pub origin: DVec2,
    pub step: f64,
    pub size: [usize; 2],
    /// Row by row along x.
    pub values: Vec<f64>,
}

/// More points along one side are not taken.
const FINEST: usize = 700;

impl Field {
    /// A grid round the box `lo` to `hi` with at least two steps free on every
    /// side, all of it at `value`. The step is larger than asked where there
    /// would be too many points.
    pub fn round(lo: DVec2, hi: DVec2, step: f64, value: f64) -> Field {
        let least = (hi - lo).max_element() / FINEST as f64;
        let step = step.max(least).max(1e-6);
        let count = |k: usize| ((hi[k] - lo[k]) / step).ceil().max(0.0) as usize + 5;
        let size = [count(0), count(1)];
        Field {
            origin: lo - DVec2::splat(2.0 * step),
            step,
            size,
            values: vec![value; size[0] * size[1]],
        }
    }

    pub fn at(&self, i: usize, j: usize) -> DVec2 {
        self.origin + self.step * DVec2::new(i as f64, j as f64)
    }

    /// The lines at 0. The border of the grid must be below it.
    pub fn lines(&self) -> Vec<Vec<DVec2>> {
        let [nx, ny] = self.size;
        // The sides of the squares by number: from a point to the right, and
        // from it upwards.
        let right = |i: usize, j: usize| 2 * (j * nx + i);
        let above = |i: usize, j: usize| 2 * (j * nx + i) + 1;
        let mut next: HashMap<usize, usize> = HashMap::new();
        let mut starts: Vec<usize> = Vec::new();
        for j in 0..ny.saturating_sub(1) {
            for i in 0..nx.saturating_sub(1) {
                let corner = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let inside = corner.map(|(i, j)| self.values[j * nx + i] > 0.0);
                if inside.iter().all(|v| *v == inside[0]) {
                    continue;
                }
                let side = [right(i, j), above(i + 1, j), right(i, j + 1), above(i, j)];
                // Round the square: each run of corners inside is cut off by
                // a line from where the run ends to where it began.
                for k in 0..4 {
                    if !(inside[k] && !inside[(k + 1) % 4]) {
                        continue;
                    }
                    let mut first = k;
                    while inside[(first + 3) % 4] {
                        first = (first + 3) % 4;
                    }
                    next.insert(side[k], side[(first + 3) % 4]);
                    starts.push(side[k]);
                }
            }
        }
        let place = |side: usize| {
            let (at, up) = (side / 2, side % 2);
            let (i, j) = (at % nx, at / nx);
            let other = if up == 1 { (i, j + 1) } else { (i + 1, j) };
            let a = self.values[at];
            let b = self.values[other.1 * nx + other.0];
            let t = (a / (a - b)).clamp(0.0, 1.0);
            self.at(i, j).lerp(self.at(other.0, other.1), t)
        };
        let mut out = Vec::new();
        for start in starts {
            let mut ring = Vec::new();
            let mut at = start;
            while let Some(to) = next.remove(&at) {
                ring.push(place(at));
                at = to;
            }
            ring.dedup_by(|a, b| a.distance(*b) < 1e-9);
            if ring.len() > 2 {
                out.push(ring);
            }
        }
        out
    }
}

/// `ring` with fewer corners, none of those left out farther than `far` from
/// it (Douglas and Peucker, 1973).
pub(super) fn thinned(ring: &[DVec2], far: f64) -> Vec<DVec2> {
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let away = |i: &usize, j: &usize| {
        let d = |k: usize| ring[k].distance_squared(ring[0]);
        d(*i).total_cmp(&d(*j))
    };
    let half = (1..n).max_by(away).unwrap_or(n / 2);
    let mut kept = vec![false; n + 1];
    (kept[0], kept[half], kept[n]) = (true, true, true);
    let mut open = vec![(0, half), (half, n)];
    while let Some((a, b)) = open.pop() {
        let (p, q) = (ring[a], ring[b % n]);
        let d = q - p;
        let off = |k: usize| {
            let t = (ring[k] - p).dot(d) / d.length_squared().max(f64::MIN_POSITIVE);
            ring[k].distance(p + d * t.clamp(0.0, 1.0))
        };
        let worst = (a + 1..b).max_by(|i, j| off(*i).total_cmp(&off(*j)));
        if let Some(k) = worst.filter(|k| off(*k) > far) {
            kept[k] = true;
            open.extend([(a, k), (k, b)]);
        }
    }
    (0..n).filter(|k| kept[*k]).map(|k| ring[k]).collect()
}
