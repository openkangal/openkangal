// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part as its largest radius over the axis. What is not round counts at its
//! largest radius: the lathe leaves it round.

use glam::{DVec2, DVec3, Vec3Swizzles};
use std::f64::consts::PI;

/// Places (z, r) from the front to the chuck; two of one z are a step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub points: Vec<DVec2>,
}

/// Places on the axis that agree so well are one, mm.
const SAME: f64 = 1e-6;

/// Without the points that lie between their neighbours.
fn plain(points: Vec<DVec2>) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(points.len());
    for p in points {
        while let [.., a, b] = out[..] {
            let on = (p - a).normalize_or_zero();
            let along = (b - a).dot(on);
            let between = along >= 0.0 && along <= (p - a).length();
            if !between || (b - a).perp_dot(on).abs() > 1e-7 {
                break;
            }
            out.pop();
        }
        if out.last().is_none_or(|l| l.distance(p) > 1e-9) {
            out.push(p);
        }
    }
    out
}

impl Outline {
    pub fn new(points: Vec<DVec2>) -> Outline {
        Outline {
            points: plain(points),
        }
    }

    /// Of triangles about the Z axis.
    pub fn of(triangles: impl IntoIterator<Item = [DVec3; 3]>) -> Outline {
        // The largest radius at a height is met on an edge.
        let mut edges: Vec<[DVec3; 2]> = Vec::new();
        for t in triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if a.z - b.z > SAME {
                    edges.push([a, b]);
                } else if b.z - a.z > SAME {
                    edges.push([b, a]);
                }
            }
        }
        let mut zs: Vec<f64> = edges.iter().flatten().map(|p| p.z).collect();
        zs.sort_by(|a, b| b.total_cmp(a));
        zs.dedup_by(|a, b| (*a - *b).abs() <= SAME);
        if zs.len() < 2 {
            return Outline::default();
        }
        let mut far = vec![[0.0f64; 2]; zs.len() - 1];
        let index = |z: f64| zs.partition_point(|v| *v > z + 2.0 * SAME);
        for [a, b] in &edges {
            let at = |z: f64| {
                let t = ((a.z - z) / (a.z - b.z)).clamp(0.0, 1.0);
                a.xy().lerp(b.xy(), t).length()
            };
            for k in index(a.z)..index(b.z).min(far.len()) {
                far[k][0] = far[k][0].max(at(zs[k]));
                far[k][1] = far[k][1].max(at(zs[k + 1]));
            }
        }
        let each = far.iter().enumerate();
        Outline::new(
            each.flat_map(|(k, r)| [DVec2::new(zs[k], r[0]), DVec2::new(zs[k + 1], r[1])])
                .collect(),
        )
    }

    pub fn front(&self) -> f64 {
        self.points.first().map_or(0.0, |p| p.x)
    }

    pub fn back(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.x)
    }

    pub fn largest(&self) -> f64 {
        self.points.iter().map(|p| p.y).fold(0.0, f64::max)
    }

    /// The larger radius at `z`; `None` beyond its ends.
    pub fn radius(&self, z: f64) -> Option<f64> {
        let on = |p: &&[DVec2]| p[0].x >= z && z >= p[1].x;
        let one = |p: &[DVec2]| {
            let long = p[0].x - p[1].x;
            match long < 1e-12 {
                true => p[0].y.max(p[1].y),
                false => p[0].y + (p[1].y - p[0].y) * (p[0].x - z) / long,
            }
        };
        let all = self.points.windows(2).filter(on).map(one);
        all.fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))))
    }

    /// The largest radius between `lo` and `hi`; what only touches an end is out.
    pub fn most(&self, lo: f64, hi: f64) -> f64 {
        let (lo, hi) = (lo + SAME, hi - SAME);
        let inside = self.points.iter().filter(|p| p.x > lo && p.x < hi);
        let ends = [lo, hi].into_iter().filter_map(|z| self.radius(z));
        inside.map(|p| p.y).chain(ends).fold(0.0, f64::max)
    }

    /// mm3.
    pub fn volume(&self) -> f64 {
        let one = |p: &[DVec2]| {
            let (r, s) = (p[0].y, p[1].y);
            (p[0].x - p[1].x) * (r * r + r * s + s * s) * PI / 3.0
        };
        self.points.windows(2).map(one).sum()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Three steps of 40: 30, 45 and 56 across.
    pub(crate) fn shaft() -> Outline {
        let p = [
            (0.0, 15.0),
            (-40.0, 15.0),
            (-40.0, 22.5),
            (-80.0, 22.5),
            (-80.0, 28.0),
            (-120.0, 28.0),
        ];
        Outline::new(p.map(DVec2::from).to_vec())
    }

    #[test]
    fn the_volume_a_stepped_shaft_leaves_of_its_bar() {
        let bar = PI * 900.0 * 120.0;
        assert!((bar - shaft().volume() - 148_880.075_9).abs() < 1e-3);
        assert_eq!(shaft().radius(-40.0), Some(22.5));
        assert_eq!(shaft().radius(-20.0), Some(15.0));
        assert_eq!(shaft().radius(-121.0), None);
    }

    /// A square bar 20 by 20 with a round neck: the square counts at its corners.
    #[test]
    fn an_outline_from_triangles_goes_over_the_corners() {
        let ring = |z: f64, n: usize, r: f64| -> Vec<DVec3> {
            let at = |k: usize| 2.0 * PI * k as f64 / n as f64;
            (0..n)
                .map(|k| DVec3::new(r * at(k).cos(), r * at(k).sin(), z))
                .collect()
        };
        let tube = |a: Vec<DVec3>, b: Vec<DVec3>| {
            let n = a.len();
            let mut out = Vec::new();
            for k in 0..n {
                let l = (k + 1) % n;
                out.push([a[k], b[k], b[l]]);
                out.push([a[k], b[l], a[l]]);
            }
            out
        };
        let corner = 10.0 * 2f64.sqrt();
        let neck = tube(ring(0.0, 64, 8.0), ring(-10.0, 64, 8.0));
        let square = tube(ring(-10.0, 4, corner), ring(-30.0, 4, corner));
        let found = Outline::of(neck.into_iter().chain(square));
        let want = [(0.0, 8.0), (-10.0, 8.0), (-10.0, corner), (-30.0, corner)];
        assert_eq!(found.points.len(), 4, "{found:?}");
        for (a, b) in found.points.iter().zip(want) {
            assert!(a.distance(DVec2::from(b)) < 1e-9, "{a}");
        }
    }
}
