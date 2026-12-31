// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closest points of a B-spline curve, with what the search needs of the
//! curve prepared once (docs/design/large-documents.md, "Splines").
//!
//! A signed distance to an extruded spline face, a point tested against a
//! spline edge, a marched step on either: all ask for the closest point,
//! hundreds of thousands of times on the same curve. The Bezier pieces cut
//! until each has a single stationary parameter do not depend on the point
//! asked for, nor do the samples the local minima start from, nor the
//! smallest radius of curvature. The curve keeps them once made
//! ([`Derived`]).

use super::query::{hull, split_bezier};
use super::{Bspline, Vector, H};
use std::sync::{Arc, OnceLock};

/// A piece of the curve over `[t0, t1]` whose control polygon turns by less
/// than 60 degrees, in the box `[lo, hi]`.
#[derive(Clone, Copy)]
struct Leaf<P> {
    t0: f64,
    t1: f64,
    lo: P,
    hi: P,
}

/// Leaves to a box above them.
const GROUP: usize = 16;

/// The leaves in parameter order, with a box around every [`GROUP`] of them.
struct Leaves<P> {
    leaves: Vec<Leaf<P>>,
    groups: Vec<(P, P)>,
}

/// A point of the curve the local minima are looked for from.
#[derive(Clone, Copy)]
struct Sample<P> {
    t: f64,
    point: P,
    tangent: P,
}

/// What a curve keeps once worked out. Derived data: two curves are equal
/// whatever theirs hold. A clone shares it with the curve it was made from,
/// so whatever changes a curve goes through a constructor.
pub(super) struct Derived<P>(Arc<Kept<P>>);

struct Kept<P> {
    leaves: OnceLock<Leaves<P>>,
    samples: OnceLock<Vec<Sample<P>>>,
    radius: OnceLock<f64>,
}

impl<P> Default for Derived<P> {
    fn default() -> Self {
        Derived(Arc::new(Kept {
            leaves: OnceLock::new(),
            samples: OnceLock::new(),
            radius: OnceLock::new(),
        }))
    }
}

impl<P> Clone for Derived<P> {
    fn clone(&self) -> Self {
        Derived(self.0.clone())
    }
}

impl<P> PartialEq for Derived<P> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<P> std::fmt::Debug for Derived<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Derived")
    }
}

/// Distance from `q` to the box `[lo, hi]` (0 inside).
fn box_distance<P: Vector>(q: P, lo: P, hi: P) -> f64 {
    (0..P::DIM)
        .map(|i| {
            let (x, a, b) = (q.coord(i), lo.coord(i), hi.coord(i));
            let d = (a - x).max(x - b).max(0.0);
            d * d
        })
        .sum::<f64>()
        .sqrt()
}

/// Whether the directions of the control polygon of a piece lie within 60°
/// of each other (zero-length legs ignored).
fn narrow<P: Vector>(pts: &[H<P>]) -> bool {
    let legs: Vec<P> = pts
        .windows(2)
        .map(|w| w[1].point() - w[0].point())
        .filter(|d| d.norm() > 0.0)
        .collect();
    legs.iter().enumerate().all(|(i, a)| {
        legs[i + 1..]
            .iter()
            .all(|b| a.dot(*b) >= 0.5 * a.norm() * b.norm())
    })
}

impl<P: Vector> Bspline<P> {
    /// The smallest radius of curvature, worked out by `make` the first
    /// time.
    pub(crate) fn radius_or(&self, make: impl FnOnce() -> f64) -> f64 {
        *self.derived.0.radius.get_or_init(make)
    }

    fn samples(&self) -> &[Sample<P>] {
        self.derived.0.samples.get_or_init(|| {
            let [a, b] = self.domain();
            let k = 2 * (self.degree + 1) + 2;
            let mut ts = vec![a];
            for w in self.breaks().windows(2) {
                ts.extend((1..=k).map(|j| w[0] + (w[1] - w[0]) * j as f64 / k as f64));
            }
            let last = ts.len() - 1;
            ts[last] = b;
            ts.into_iter()
                .map(|t| Sample {
                    t,
                    point: self.eval(t),
                    tangent: self.d1(t),
                })
                .collect()
        })
    }

    fn leaves(&self) -> &Leaves<P> {
        self.derived.0.leaves.get_or_init(|| {
            let mut leaves = Vec::new();
            for (t0, t1, h) in self.bezier_hom() {
                cut(t0, t1, h, 0, &mut leaves);
            }
            let groups = leaves
                .chunks(GROUP)
                .map(|c| {
                    c[1..].iter().fold((c[0].lo, c[0].hi), |(lo, hi), l| {
                        (lo.min_by(l.lo), hi.max_by(l.hi))
                    })
                })
                .collect();
            Leaves { leaves, groups }
        })
    }

    /// Every local minimum of the distance from `q` to the curve, as
    /// `(parameter, distance)` in parameter order: dense samples on every
    /// knot span seed a safeguarded Newton iteration on
    /// `f(t) = C'(t)·(C(t) − q)` within the samples' bracket.
    pub fn local_minima(&self, q: P) -> Vec<(f64, f64)> {
        let [a, b] = self.domain();
        let samples = self.samples();
        let n = samples.len();
        let ds: Vec<f64> = samples.iter().map(|s| (s.point - q).norm()).collect();
        let periodic = self.periodic;
        let mut out: Vec<(f64, f64)> = Vec::new();
        for j in 0..n {
            if periodic && j == n - 1 {
                break; // same point as j = 0
            }
            let prev = if j > 0 {
                Some(j - 1)
            } else if periodic {
                Some(n - 2)
            } else {
                None
            };
            let next = if j + 1 < n { Some(j + 1) } else { None };
            let is_min = prev.is_none_or(|i| ds[j] <= ds[i]) && next.is_none_or(|i| ds[j] <= ds[i]);
            if !is_min {
                continue;
            }
            let lo = match prev {
                Some(i) if i < j => samples[i].t,
                Some(_) => samples[n - 2].t - (b - a),
                None => a,
            };
            let hi = next.map_or(b, |i| samples[i].t);
            let t = self.refine_min(q, samples[j].t, lo, hi);
            let d = (self.eval(t) - q).norm();
            let (t, d) = if d <= ds[j] {
                (t, d)
            } else {
                (samples[j].t, ds[j])
            };
            out.push((self.normalize(t), d));
        }
        // A minimum between two samples whose distances do not show it (a
        // sharp turn): `C'·(C − q)` changes sign from − to + there.
        let gs: Vec<f64> = samples.iter().map(|s| s.tangent.dot(s.point - q)).collect();
        for j in 0..n - 1 {
            if gs[j] < 0.0 && gs[j + 1] > 0.0 {
                let t = self.refine_min(
                    q,
                    0.5 * (samples[j].t + samples[j + 1].t),
                    samples[j].t,
                    samples[j + 1].t,
                );
                out.push((self.normalize(t), (self.eval(t) - q).norm()));
            }
        }
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
        let eps = 1e-9 * (b - a);
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for m in out {
            match merged.last_mut() {
                Some(last) if (m.0 - last.0).abs() <= eps => {
                    if m.1 < last.1 {
                        *last = m;
                    }
                }
                _ => merged.push(m),
            }
        }
        if periodic && merged.len() > 1 {
            let (first, last) = (merged[0], merged[merged.len() - 1]);
            if (first.0 + (b - a) - last.0).abs() <= eps {
                if last.1 < first.1 {
                    merged[0] = last;
                }
                merged.pop();
            }
        }
        merged
    }

    /// The closest point of the curve to `q` and its parameter.
    ///
    /// A global search on pieces of the curve small enough that the
    /// directions of the control polygon lie within 60° of each other. In
    /// such a piece `C'(t)·(C(t) − C(s))` has the sign of `t − s`, so a
    /// point on the curve has a single stationary parameter there and
    /// inversion is exact. The piece whose hull box is nearest gives a first
    /// distance by a safeguarded Newton iteration; every other piece whose
    /// box is nearer than the best so far is searched too.
    pub fn closest(&self, q: P) -> (f64, P) {
        let [a, b] = self.domain();
        let t = self.normalize(self.closest_from(q, a, b, 0.0));
        (t, self.eval(t))
    }

    /// Every local minimum whose distance is within `tol` of the smallest
    /// (several when the closest point is not unique).
    pub fn closest_all(&self, q: P, tol: f64) -> Vec<(f64, f64)> {
        let mut all = self.local_minima(q);
        let (t, p) = self.closest(q);
        let d = (p - q).norm();
        let eps = 1e-9 * (self.domain()[1] - self.domain()[0]);
        if !all.iter().any(|m| (m.0 - t).abs() <= eps) {
            all.push((t, d));
            all.sort_by(|x, y| x.0.total_cmp(&y.0));
        }
        let best = all.iter().map(|m| m.1).fold(f64::INFINITY, f64::min);
        all.into_iter().filter(|m| m.1 <= best + tol).collect()
    }

    /// Parameter of the closest point within `[t0, t1]` (periodic curves:
    /// `t0 < t1 ≤ t0 + T`, result in that range).
    pub fn closest_in(&self, q: P, t0: f64, t1: f64) -> f64 {
        let [a, b] = self.domain();
        let Some(period) = self.period() else {
            // The part of the range on the curve; past an end, that end.
            let (lo, hi) = (t0.max(a), t1.min(b));
            return self.closest_from(q, lo, hi, 0.0).clamp(t0, t1);
        };
        // The turns of the domain the range reaches into.
        let first = ((t0 - a) / period).floor();
        let mut best: Option<(f64, f64)> = None;
        for turn in [first, first + 1.0] {
            let shift = turn * period;
            let (lo, hi) = (t0.max(a + shift), t1.min(b + shift));
            if lo > hi {
                continue;
            }
            let t = self.closest_from(q, lo, hi, shift);
            let d = (self.eval(t) - q).norm();
            if best.is_none_or(|x| d < x.1) {
                best = Some((t, d));
            }
        }
        best.map_or(t0, |x| x.0).clamp(t0, t1)
    }

    /// The parameter in `[t0, t1]`, a range within the domain moved by
    /// `shift` (whole periods), of the point closest to `q`.
    fn closest_from(&self, q: P, t0: f64, t1: f64, shift: f64) -> f64 {
        let mut best = (t0, (self.eval(t0) - q).norm());
        if t1 <= t0 {
            return best.0;
        }
        let end = (self.eval(t1) - q).norm();
        if end < best.1 {
            best = (t1, end);
        }
        let Leaves { leaves, groups } = self.leaves();
        // The leaves within the range.
        let from = leaves.partition_point(|l| l.t1 + shift <= t0);
        let to = leaves.partition_point(|l| l.t0 + shift < t1).max(from);
        let search = |i: usize, best: &mut (f64, f64)| {
            let l = &leaves[i];
            let (lo, hi) = ((l.t0 + shift).max(t0), (l.t1 + shift).min(t1));
            let t = self.refine_min(q, 0.5 * (lo + hi), lo, hi);
            for c in [t, lo, hi] {
                let d = (self.eval(c) - q).norm();
                if d < best.1 {
                    *best = (c, d);
                }
            }
        };
        // The leaf with the nearest box first: usually the only one.
        let mut near: Option<(f64, usize)> = None;
        each_leaf(from, to, |i, whole| {
            let limit = near.map_or(best.1, |n| n.0);
            if let Some(g) = whole {
                return box_distance(q, groups[g].0, groups[g].1) < limit;
            }
            let d = box_distance(q, leaves[i].lo, leaves[i].hi);
            if d < limit {
                near = Some((d, i));
            }
            true
        });
        let Some((_, nearest)) = near else {
            return best.0;
        };
        search(nearest, &mut best);
        each_leaf(from, to, |i, whole| {
            if let Some(g) = whole {
                return box_distance(q, groups[g].0, groups[g].1) <= best.1;
            }
            if i != nearest && box_distance(q, leaves[i].lo, leaves[i].hi) <= best.1 {
                search(i, &mut best);
            }
            true
        });
        best.0
    }
}

/// Visits the leaves `from..to`, each group first asked for as a whole
/// (`Some(group)`): false skips it.
fn each_leaf(from: usize, to: usize, mut visit: impl FnMut(usize, Option<usize>) -> bool) {
    let mut i = from;
    while i < to {
        let g = i / GROUP;
        let end = ((g + 1) * GROUP).min(to);
        if visit(i, Some(g)) {
            for k in i..end {
                visit(k, None);
            }
        }
        i = end;
    }
}

/// Cuts a Bezier piece in halves until each is narrow (or a point).
fn cut<P: Vector>(t0: f64, t1: f64, h: Vec<H<P>>, depth: usize, out: &mut Vec<Leaf<P>>) {
    let (lo, hi) = hull(&h);
    let tiny = (hi - lo).norm() <= 1e-12 * (1.0 + lo.norm().max(hi.norm()));
    if depth >= 48 || tiny || narrow(&h) {
        out.push(Leaf { t0, t1, lo, hi });
        return;
    }
    let mid = 0.5 * (t0 + t1);
    let (l, r) = split_bezier(&h, 0.5);
    cut(t0, mid, l, depth + 1, out);
    cut(mid, t1, r, depth + 1, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    /// The closest point agrees with a dense sampling, over the whole curve
    /// and over ranges, also across the seam of a closed one, whatever was
    /// asked before (the kept pieces do not depend on the point).
    #[test]
    fn closest_points_agree_with_dense_samples() {
        let pts: Vec<DVec2> = (0..14)
            .map(|k| {
                let a = std::f64::consts::TAU * k as f64 / 14.0;
                let r = 10.0 + 3.0 * (3.0 * a).cos();
                DVec2::new(r * a.cos(), r * a.sin())
            })
            .collect();
        let knots: Vec<f64> = (0..=14).map(f64::from).collect();
        let ring = Bspline::periodic(3, &knots, pts, None).unwrap();
        let open = ring.segment(1.3, 9.6).unwrap();
        for (c, ranges) in [
            (
                &ring,
                vec![[0.0, 14.0], [2.5, 7.1], [11.0, 18.5], [-3.0, 1.0]],
            ),
            (&open, vec![[1.3, 9.6], [2.0, 2.4], [5.0, 9.6]]),
        ] {
            for k in 0..60 {
                let q = DVec2::new(f64::from(k * 7 % 31) - 15.0, f64::from(k * 11 % 29) - 14.0);
                for r in &ranges {
                    let t = c.closest_in(q, r[0], r[1]);
                    assert!(t >= r[0] && t <= r[1]);
                    let d = c.eval(t).distance(q);
                    let dense = (0..=4000)
                        .map(|i| r[0] + (r[1] - r[0]) * f64::from(i) / 4000.0)
                        .map(|t| c.eval(t).distance(q))
                        .fold(f64::INFINITY, f64::min);
                    assert!(d <= dense + 1e-12, "{q} {r:?}: {d} {dense}");
                    assert!(dense - d < 1e-3);
                }
                let whole = c.closest(q).1.distance(q);
                let min = c
                    .local_minima(q)
                    .iter()
                    .map(|m| m.1)
                    .fold(f64::INFINITY, f64::min);
                assert!((whole - min).abs() < 1e-9);
            }
        }
    }

    /// A clone keeps what the curve worked out; a curve made from it with
    /// other parameters does not.
    #[test]
    fn a_changed_copy_starts_afresh() {
        let c = Bspline::bezier(
            vec![DVec2::ZERO, DVec2::new(3.0, 5.0), DVec2::new(8.0, 0.0)],
            None,
        )
        .unwrap();
        let q = DVec2::new(4.0, 2.0);
        let t = c.closest(q).0;
        let d = c.reparametrized(10.0, 20.0).unwrap();
        assert!((d.closest(q).0 - (10.0 + 10.0 * t)).abs() < 1e-9);
        assert_eq!(c, c.clone());
    }
}
