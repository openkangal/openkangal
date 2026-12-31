// SPDX-License-Identifier: AGPL-3.0-or-later
//! A closed skin of triangles and what of it lies below a plane. The volume is summed by
//! tetrahedra from a point in the plane, so the lid the plane cuts adds nothing and need not be
//! made.

use glam::{DMat2, DVec2, DVec3};
use std::collections::HashMap;

/// Triangles with their corners anticlockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    pub triangles: Vec<[DVec3; 3]>,
}

/// What of a skin lies below a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Below {
    pub volume: f64,
    /// The middle of the volume.
    pub middle: DVec3,
    /// Of the cut itself: its area, its middle, and its second moments about that along the
    /// two directions of [`axes_of`].
    pub area: f64,
    pub centre: DVec3,
    pub second: DMat2,
}

/// Two directions in the plane square to `up`; with it they turn as x, y and z do.
pub fn axes_of(up: DVec3) -> [DVec3; 2] {
    let aside = if up.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let first = up.cross(aside).normalize();
    [first, up.cross(first)]
}

fn outer(a: DVec2) -> DMat2 {
    DMat2::from_cols(a * a.x, a * a.y)
}

/// The part of the outline `of` on which `depth` is above 0.
fn clipped(of: &[DVec3], depth: impl Fn(DVec3) -> f64) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(of.len() + 1);
    for (i, a) in of.iter().enumerate() {
        let b = of[(i + 1) % of.len()];
        let (da, db) = (depth(*a), depth(b));
        if da > 0.0 {
            out.push(*a);
        }
        if (da > 0.0) != (db > 0.0) {
            out.push(*a + (b - *a) * (da / (da - db)));
        }
    }
    out
}

/// Volume and its first moment about `from` of the fan of an outline seen from there.
fn fan(of: &[DVec3], from: DVec3) -> (f64, DVec3) {
    let (mut volume, mut first) = (0.0, DVec3::ZERO);
    for i in 1..of.len().saturating_sub(1) {
        let [a, b, c] = [of[0], of[i], of[i + 1]].map(|p| p - from);
        let v = a.dot(b.cross(c)) / 6.0;
        volume += v;
        first += (a + b + c) * (v / 4.0);
    }
    (volume, first)
}

impl Skin {
    /// The sum of its areas as vectors over that of their sizes: 0 when it is closed.
    pub fn gap(&self) -> f64 {
        let area = |t: &[DVec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
        let sum: DVec3 = self.triangles.iter().map(area).sum();
        let all: f64 = self.triangles.iter().map(|t| area(t).length()).sum();
        sum.length() / all.max(f64::MIN_POSITIVE)
    }

    pub fn volume(&self) -> f64 {
        let from = self.triangles.first().map_or(DVec3::ZERO, |t| t[0]);
        self.triangles.iter().map(|t| fan(t, from).0).sum()
    }

    /// The least and the greatest height along `up`.
    pub fn reach(&self, up: DVec3) -> [f64; 2] {
        let heights = self.triangles.iter().flatten().map(|p| p.dot(up));
        heights.fold([f64::INFINITY, f64::NEG_INFINITY], |[l, h], z| {
            [l.min(z), h.max(z)]
        })
    }

    /// The skin without that of its shut in hollows: water does not get to them, whatever is
    /// in them. `same`: corners this near are one.
    pub fn outside(&self, same: f64) -> Skin {
        let mut numbers: HashMap<[i64; 3], usize> = HashMap::new();
        let mut joined: Vec<usize> = Vec::new();
        fn first(joined: &mut [usize], mut i: usize) -> usize {
            while joined[i] != i {
                joined[i] = joined[joined[i]];
                i = joined[i];
            }
            i
        }
        let mut of = Vec::with_capacity(self.triangles.len());
        for t in &self.triangles {
            let own = t.map(|p| {
                let key = (p / same).round().to_array().map(|v| v as i64);
                let next = joined.len();
                let n = *numbers.entry(key).or_insert(next);
                if n == next {
                    joined.push(n);
                }
                n
            });
            let roots = own.map(|n| first(&mut joined, n));
            joined[roots[1]] = roots[0];
            let last = first(&mut joined, roots[2]);
            let now = first(&mut joined, roots[0]);
            joined[last] = now;
            of.push(own[0]);
        }
        let roots: Vec<usize> = of.iter().map(|n| first(&mut joined, *n)).collect();
        let mut volumes: HashMap<usize, (f64, DVec3)> = HashMap::new();
        for (t, root) in self.triangles.iter().zip(&roots) {
            let own = volumes.entry(*root).or_insert((0.0, t[0]));
            own.0 += fan(t, own.1).0;
        }
        let kept = self.triangles.iter().zip(&roots);
        Skin {
            triangles: (kept.filter(|(_, r)| volumes[*r].0 > 0.0))
                .map(|(t, _)| *t)
                .collect(),
        }
    }

    /// What lies below the plane `up . x = height`.
    pub fn below(&self, up: DVec3, height: f64) -> Below {
        let from = up * height;
        let axes = axes_of(up);
        let depth = |p: DVec3| height - p.dot(up);
        let flat = |p: DVec3| DVec2::from(axes.map(|a| (p - from).dot(a)));
        let (mut volume, mut first) = (0.0, DVec3::ZERO);
        let (mut area, mut about, mut second) = (0.0, DVec2::ZERO, DMat2::ZERO);
        for t in &self.triangles {
            let depths = t.map(depth);
            if depths.iter().all(|d| *d <= 0.0) {
                continue;
            }
            if depths.iter().all(|d| *d > 0.0) {
                let (v, f) = fan(t, from);
                volume += v;
                first += f;
                continue;
            }
            let (v, f) = fan(&clipped(t, depth), from);
            volume += v;
            first += f;
            // The piece of the waterline, from where the outline comes out of the water to
            // where it goes in: round the cut with the wet side below.
            let mut ends = [DVec2::ZERO; 2];
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let (da, db) = (depths[i], depths[(i + 1) % 3]);
                if (da > 0.0) != (db > 0.0) {
                    ends[usize::from(da <= 0.0)] = flat(a + (b - a) * (da / (da - db)));
                }
            }
            let [p, q] = ends;
            let c = p.perp_dot(q);
            area += c / 2.0;
            about += (p + q) * (c / 6.0);
            second += (outer(p) + outer(q) + outer(p + q)) * (c / 24.0);
        }
        if area < 0.0 {
            (area, about, second) = (-area, -about, second * -1.0);
        }
        let middle = |sum: DVec3, by: f64| match by > 0.0 {
            true => from + sum / by,
            false => from,
        };
        if area > 0.0 {
            second -= outer(about) * (1.0 / area);
        }
        Below {
            volume,
            middle: middle(first, volume),
            area,
            centre: middle(axes[0] * about.x + axes[1] * about.y, area),
            second,
        }
    }

    /// Volume and its first moment along `along` of what lies below both planes: `up . x =
    /// height` and `along . x = at`. The two may not be parallel.
    pub fn below_both(&self, up: DVec3, height: f64, along: DVec3, at: f64) -> [f64; 2] {
        // A point in both planes, so neither lid adds anything.
        let both = up.dot(along);
        let part = 1.0 / (1.0 - both * both);
        let from = up * ((height - at * both) * part) + along * ((at - height * both) * part);
        let (mut volume, mut first) = (0.0, DVec3::ZERO);
        for t in &self.triangles {
            let wet = clipped(t, |p| height - p.dot(up));
            let (v, f) = fan(&clipped(&wet, |p| at - p.dot(along)), from);
            volume += v;
            first += f;
        }
        [volume, first.dot(along) + volume * at]
    }

    /// The height of the plane square to `up` that has `volume` below it. `None`: the skin
    /// has not so much room.
    pub fn level(&self, up: DVec3, volume: f64) -> Option<f64> {
        let [mut low, mut high] = self.reach(up);
        let size = high - low;
        if size.is_nan() || size <= 0.0 || !(0.0..=self.volume()).contains(&volume) {
            return None;
        }
        let mut height = 0.5 * (low + high);
        for _ in 0..200 {
            let b = self.below(up, height);
            if b.volume > volume {
                high = height;
            } else {
                low = height;
            }
            let mut next = height - (b.volume - volume) / b.area.max(f64::MIN_POSITIVE);
            if !(next > low && next < high) {
                next = 0.5 * (low + high);
            }
            let step = (next - height).abs();
            height = next;
            if step <= 1e-14 * size {
                break;
            }
        }
        Some(height)
    }
}
