// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values of one set of points read at the places of another: an even slope
//! through the nearest ones, those near by counted most. What changes evenly
//! is read exactly, whatever the two meshes are.

use glam::DVec3;

use crate::tree::{Bounds, Tree};

/// So many of the nearest points count.
const NEAR: usize = 16;
/// Nothing is read at a place whose nearest point is farther away than this
/// part of the reach of those that count: it lies outside of them.
const OUTSIDE: f64 = 0.7;

/// Points whose values can be read between them.
pub struct Overlay {
    points: Vec<DVec3>,
    tree: Tree,
    /// About how far one point is from the next.
    apart: f64,
}

/// What a value at a place is made of: numbers of points and their shares.
pub type Shares = Vec<(u32, f64)>;

impl Overlay {
    /// `None` for fewer points than count at a place.
    pub fn new(points: &[DVec3]) -> Option<Overlay> {
        if points.len() <= NEAR || points.iter().any(|p| !p.is_finite()) {
            return None;
        }
        let all = Bounds::of(points.iter().copied());
        let apart = all.size() / (points.len() as f64).cbrt();
        let boxes = points.iter().map(|p| Bounds::of([*p])).collect();
        (apart > 0.0).then(|| Overlay {
            points: points.to_vec(),
            tree: Tree::new(boxes),
            apart,
        })
    }

    /// The nearest points to `at` and the distance of the first that does not
    /// count.
    fn near(&self, at: DVec3) -> (Vec<(u32, f64)>, f64) {
        let mut reach = 1.5 * self.apart;
        // The whole cloud is met after a few rounds, wherever `at` lies.
        for _ in 0..60 {
            let found = self.tree.around(at, reach);
            if found.len() > NEAR {
                let far = |i: u32| (i, self.points[i as usize].distance(at));
                let mut all: Vec<_> = found.into_iter().map(far).collect();
                all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                let h = all[NEAR].1;
                all.truncate(NEAR);
                return (all, h);
            }
            reach *= 1.5;
        }
        (Vec::new(), 0.0)
    }

    /// What the value at `at` is made of; `None` outside the points, and where
    /// they all lie in one plane or in one place.
    pub fn shares(&self, at: DVec3) -> Option<Shares> {
        if !at.is_finite() {
            return None;
        }
        let (near, h) = self.near(at);
        let first = near.first()?;
        if h <= 0.0 || first.1 > OUTSIDE * h {
            return None;
        }
        // 1, x, y, z of each point, seen from the place and in the reach.
        let row = |i: u32| {
            let d = (self.points[i as usize] - at) / h;
            [1.0, d.x, d.y, d.z]
        };
        let weight = |far: f64| {
            let t = (far / h).min(1.0);
            (1.0 - t).powi(4) * (4.0 * t + 1.0)
        };
        let mut sums = [[0.0; 4]; 4];
        for (i, far) in &near {
            let (r, w) = (row(*i), weight(*far));
            for (line, a) in sums.iter_mut().zip(r) {
                for (v, b) in line.iter_mut().zip(r) {
                    *v += w * a * b;
                }
            }
        }
        // The value at the place is the first unknown: its line of the inverse
        // says how much each point adds.
        let own = solved(sums, [1.0, 0.0, 0.0, 0.0])?;
        let share = |(i, far): &(u32, f64)| {
            let r = row(*i);
            let sum: f64 = own.iter().zip(r).map(|(a, b)| a * b).sum();
            (*i, weight(*far) * sum)
        };
        Some(near.iter().map(share).collect())
    }

    /// The value at `at` of `values`, one for each point.
    pub fn read(&self, at: DVec3, values: &[f64]) -> Option<f64> {
        let shares = self.shares(at)?;
        let part = |(i, share): (u32, f64)| Some(share * values.get(i as usize)?);
        shares.into_iter().map(part).sum()
    }
}

/// Solves four equations; `None` when they do not hold each other.
fn solved(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    let size = a[0][0].abs();
    for k in 0..4 {
        let best = (k..4).max_by(|i, j| a[*i][k].abs().total_cmp(&a[*j][k].abs()))?;
        if a[best][k].abs() <= 1e-9 * size {
            return None;
        }
        a.swap(k, best);
        b.swap(k, best);
        let (row, right) = (a[k], b[k]);
        for (line, own) in a.iter_mut().zip(&mut b).skip(k + 1) {
            let f = line[k] / row[k];
            for (v, r) in line.iter_mut().zip(row) {
                *v -= f * r;
            }
            *own -= f * right;
        }
    }
    for k in (0..4).rev() {
        let known: f64 = (k + 1..4).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - known) / a[k][k];
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points without order in a unit cube (Roberts 2018).
    fn cloud(n: usize, start: f64) -> Vec<DVec3> {
        const G: f64 = 1.220_744_084_605_759_5;
        let steps = DVec3::new(1.0 / G, 1.0 / (G * G), 1.0 / (G * G * G));
        (1..=n)
            .map(|i| (DVec3::splat(start) + steps * i as f64).fract())
            .collect()
    }

    /// Places well inside the cube.
    fn places() -> Vec<DVec3> {
        let all = cloud(300, 0.25);
        all.into_iter().map(|p| p * 0.8 + 0.1).collect()
    }

    #[test]
    fn what_changes_evenly_is_read_exactly() {
        let points = cloud(4000, 0.0);
        let of = |p: DVec3| 3.0 + 2.0 * p.x - p.y + 0.5 * p.z;
        let values: Vec<f64> = points.iter().map(|p| of(*p)).collect();
        let overlay = Overlay::new(&points).unwrap();
        for p in places() {
            let v = overlay.read(p, &values).unwrap();
            assert!((v - of(p)).abs() < 1e-12, "{v} at {p}");
        }
    }

    #[test]
    fn more_points_read_a_wave_better() {
        let of = |p: DVec3| (3.0 * p.x).sin() * (2.0 * p.y).cos();
        let off = |n: usize| {
            let points = cloud(n, 0.0);
            let values: Vec<f64> = points.iter().map(|p| of(*p)).collect();
            let overlay = Overlay::new(&points).unwrap();
            let each = places().into_iter();
            let all: Vec<f64> = each
                .map(|p| (overlay.read(p, &values).unwrap() - of(p)).powi(2))
                .collect();
            (all.iter().sum::<f64>() / all.len() as f64).sqrt()
        };
        let (coarse, fine) = (off(500), off(4000));
        assert!(coarse < 0.03, "{coarse}");
        assert!(fine < 0.5 * coarse, "{fine}");
    }

    #[test]
    fn nothing_is_read_outside_or_in_a_plane() {
        let points = cloud(4000, 0.0);
        let overlay = Overlay::new(&points).unwrap();
        assert!(overlay.shares(DVec3::new(1.5, 0.5, 0.5)).is_none());
        assert!(overlay.shares(DVec3::splat(f64::NAN)).is_none());
        let flat: Vec<DVec3> = points.iter().map(|p| DVec3::new(p.x, p.y, 0.0)).collect();
        let flat = Overlay::new(&flat).unwrap();
        assert!(flat.shares(DVec3::new(0.5, 0.5, 0.0)).is_none());
        assert!(Overlay::new(&points[..NEAR]).is_none());
    }
}
