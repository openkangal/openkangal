// SPDX-License-Identifier: AGPL-3.0-or-later
//! One edge of an outline by itself: its points, where it meets another one,
//! and the edge cut into pieces.

use super::{arc_sweep, spline_points, Loop, LoopKind, Seg};
use crate::bspline::Hit2;
use glam::DVec2;
use std::sync::Arc;

/// An edge from `a` to `b`, made by curve `src`.
#[derive(Clone, Debug)]
pub(super) struct Part {
    pub a: DVec2,
    pub b: DVec2,
    pub seg: Seg,
    pub src: usize,
}

/// The edges of `l`; a circle as its two halves.
pub(super) fn parts_of(l: &Loop) -> Vec<Part> {
    match l.kind {
        LoopKind::Circle { center, radius } => {
            let ends = [DVec2::X, -DVec2::X].map(|x| center + x * radius);
            let half = |a, b| Part {
                a,
                b,
                seg: Seg::Arc {
                    center,
                    radius,
                    ccw: true,
                },
                src: l.src[0],
            };
            vec![half(ends[0], ends[1]), half(ends[1], ends[0])]
        }
        LoopKind::Chain => (0..l.points.len())
            .map(|i| Part {
                a: l.points[i],
                b: l.points[(i + 1) % l.points.len()],
                seg: l.segs[i].clone(),
                src: l.src[i],
            })
            .collect(),
    }
}

impl Part {
    /// The angle an arc turns by, positive counter-clockwise.
    fn sweep(&self) -> f64 {
        match self.seg {
            Seg::Arc {
                center, ccw: true, ..
            } => arc_sweep(center, self.a, self.b),
            Seg::Arc { center, .. } => -arc_sweep(center, self.b, self.a),
            _ => 0.0,
        }
    }

    /// The point at `t`, from 0 at the start to 1 at the end.
    pub fn at(&self, t: f64) -> DVec2 {
        match &self.seg {
            Seg::Line => self.a.lerp(self.b, t),
            Seg::Arc { center, .. } => {
                *center + DVec2::from_angle(self.sweep() * t).rotate(self.a - *center)
            }
            Seg::Spline { curve, reversed } => {
                let [lo, hi] = curve.domain();
                let t = if *reversed { 1.0 - t } else { t };
                curve.eval(lo + (hi - lo) * t)
            }
        }
    }

    /// The place of its point nearest to `p`.
    pub fn nearest(&self, p: DVec2) -> f64 {
        match &self.seg {
            Seg::Line => {
                let d = self.b - self.a;
                ((p - self.a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
            }
            Seg::Arc { center, ccw, .. } => {
                let whole = self.sweep().abs();
                let turned = match ccw {
                    true => arc_sweep(*center, self.a, p),
                    false => arc_sweep(*center, p, self.a),
                };
                if turned <= whole {
                    return turned / whole;
                }
                if self.a.distance_squared(p) <= self.b.distance_squared(p) {
                    0.0
                } else {
                    1.0
                }
            }
            Seg::Spline { curve, reversed } => {
                let [lo, hi] = curve.domain();
                let t = (curve.closest(p).0 - lo) / (hi - lo);
                if *reversed {
                    1.0 - t
                } else {
                    t
                }
            }
        }
    }

    pub fn distance(&self, p: DVec2) -> f64 {
        self.at(self.nearest(p)).distance(p)
    }

    /// The corners of a box round it.
    pub fn bounds(&self) -> (DVec2, DVec2) {
        let (lo, hi) = (self.a.min(self.b), self.a.max(self.b));
        match &self.seg {
            Seg::Line => (lo, hi),
            Seg::Arc { center, radius, .. } => (
                *center - DVec2::splat(*radius),
                *center + DVec2::splat(*radius),
            ),
            Seg::Spline { curve, .. } => {
                (curve.points().iter()).fold((lo, hi), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
            }
        }
    }

    /// Straight strokes along it, its start included and its end not.
    pub fn strokes(&self) -> Vec<DVec2> {
        match &self.seg {
            Seg::Line | Seg::Arc { .. } => vec![self.a],
            Seg::Spline { curve, .. } => {
                let n = 4 * spline_points(curve).len().max(16);
                let inner = (1..n).map(|k| self.at(k as f64 / n as f64));
                std::iter::once(self.a).chain(inner).collect()
            }
        }
    }

    /// Its middle and the way from there to a place on its left that is nearer
    /// to it than anything else of `all`, in which it is number `k`; `boxes`
    /// are the bounds of `all`.
    pub fn beside(&self, k: usize, all: &[Part], boxes: &[(DVec2, DVec2)]) -> (DVec2, DVec2) {
        let m = self.at(0.5);
        let (before, after) = (self.at(0.499), self.at(0.501));
        let mut free = 0.01 * self.a.distance(m).min(self.b.distance(m));
        for (i, (q, (lo, hi))) in all.iter().zip(boxes).enumerate() {
            let gap = (*lo - m).max(m - *hi).max(DVec2::ZERO).length();
            if gap < free && i != k {
                free = free.min(0.3 * q.distance(m));
            }
        }
        (m, (after - before).normalize_or_zero().perp() * free)
    }

    /// How often it winds round `p` more than its chord does. A point on the
    /// chord, as every one level with the centre of a circle on that of its
    /// two halves, lies on the side the count over the chords
    /// ([`super::areas::Cut::winding`]) puts it on: that of the greater x,
    /// above a level chord.
    pub fn bulge_around(&self, p: DVec2) -> i32 {
        let Seg::Arc {
            center,
            radius,
            ccw,
        } = self.seg
        else {
            return 0;
        };
        if p.distance(center) >= radius {
            return 0;
        }
        let along = self.b - self.a;
        let left = match along.perp_dot(p - self.a) {
            0.0 if along.y == 0.0 => along.x,
            0.0 => -along.y,
            off => off,
        };
        match ccw {
            true if left < 0.0 => 1,
            false if left > 0.0 => -1,
            _ => 0,
        }
    }

    /// The places where it meets `other`: crossings, touches, and the ends of
    /// one on the other (so also where they begin to run on each other).
    pub fn contacts(&self, other: &Part, tol: f64) -> Vec<DVec2> {
        let mut found = match (&self.seg, &other.seg) {
            (Seg::Line, Seg::Line) => lines(self, other),
            (Seg::Line, Seg::Arc { center, radius, .. }) => {
                line_circle(self, *center, *radius, tol)
            }
            (Seg::Arc { center, radius, .. }, Seg::Line) => {
                line_circle(other, *center, *radius, tol)
            }
            (
                Seg::Arc { center, radius, .. },
                Seg::Arc {
                    center: c,
                    radius: r,
                    ..
                },
            ) => circles((*center, *radius), (*c, *r), tol),
            (Seg::Spline { curve, .. }, Seg::Line) => {
                let hits = curve.intersect_line(other.a, other.b - other.a);
                on_curve(curve, &hits)
            }
            (Seg::Line, Seg::Spline { curve, .. }) => {
                on_curve(curve, &curve.intersect_line(self.a, self.b - self.a))
            }
            (Seg::Spline { curve, .. }, Seg::Arc { center, radius, .. })
            | (Seg::Arc { center, radius, .. }, Seg::Spline { curve, .. }) => {
                on_curve(curve, &curve.intersect_circle(*center, *radius))
            }
            (Seg::Spline { curve, .. }, Seg::Spline { curve: c, .. }) => {
                on_curve(curve, &curve.intersect(c))
            }
        };
        found.extend([self.a, self.b, other.a, other.b]);
        found.retain(|p| self.distance(*p) <= tol && other.distance(*p) <= tol);
        found
    }

    /// Its pieces between the places `at`, increasing and inside it, which are
    /// the points `points`.
    pub fn cut(&self, at: &[(f64, DVec2)]) -> Vec<Part> {
        let mut stops = vec![(0.0, self.a)];
        stops.extend_from_slice(at);
        stops.push((1.0, self.b));
        stops
            .windows(2)
            .filter_map(|w| {
                let [(t0, a), (t1, b)] = [w[0], w[1]];
                let seg = match &self.seg {
                    Seg::Spline { curve, reversed } if t0 > 0.0 || t1 < 1.0 => {
                        let [lo, hi] = curve.domain();
                        let [u, v] = match reversed {
                            true => [1.0 - t1, 1.0 - t0],
                            false => [t0, t1],
                        };
                        let piece = curve.segment(lo + (hi - lo) * u, lo + (hi - lo) * v);
                        Seg::Spline {
                            curve: Arc::new(piece.ok()?),
                            reversed: *reversed,
                        }
                    }
                    whole => whole.clone(),
                };
                let src = self.src;
                Some(Part { a, b, seg, src })
            })
            .collect()
    }

    pub fn turned_round(&self) -> Part {
        Part {
            a: self.b,
            b: self.a,
            seg: self.seg.flipped(),
            src: self.src,
        }
    }
}

fn on_curve(curve: &crate::bspline::BsplineCurve2, hits: &[Hit2]) -> Vec<DVec2> {
    let places = hits.iter().flat_map(|h| match h {
        Hit2::Point { a, .. } => vec![*a],
        Hit2::Overlap { a, .. } => a.to_vec(),
    });
    places.map(|t| curve.eval(t)).collect()
}

fn lines(p: &Part, q: &Part) -> Vec<DVec2> {
    let (d, e) = (p.b - p.a, q.b - q.a);
    let turn = d.perp_dot(e);
    // Along each other: their ends say where.
    if turn.abs() <= 1e-12 * d.length() * e.length() {
        return Vec::new();
    }
    vec![p.a + d * ((q.a - p.a).perp_dot(e) / turn)]
}

/// Where the line of `p` meets a circle; one point where it only touches.
fn line_circle(p: &Part, center: DVec2, radius: f64, tol: f64) -> Vec<DVec2> {
    let along = (p.b - p.a).normalize_or_zero();
    let foot = p.a + along * (center - p.a).dot(along);
    let off = foot.distance(center);
    if (off - radius).abs() <= tol {
        return vec![foot];
    }
    if off > radius {
        return Vec::new();
    }
    let half = (radius * radius - off * off).sqrt();
    vec![foot - along * half, foot + along * half]
}

fn circles((a, r): (DVec2, f64), (b, s): (DVec2, f64), tol: f64) -> Vec<DVec2> {
    let d = a.distance(b);
    // The same circle: the ends say where the arcs run on each other.
    if d <= tol && (r - s).abs() <= tol {
        return Vec::new();
    }
    let along = (b - a) / d.max(1e-300);
    if (d - (r + s)).abs() <= tol {
        return vec![a + along * r];
    }
    if (d - (r - s).abs()).abs() <= tol {
        return vec![a + along * if r > s { r } else { -r }];
    }
    if d > r + s || d < (r - s).abs() {
        return Vec::new();
    }
    let x = (d * d + r * r - s * s) / (2.0 * d);
    let y = (r * r - x * x).max(0.0).sqrt();
    let (foot, up) = (a + along * x, along.perp() * y);
    vec![foot - up, foot + up]
}
