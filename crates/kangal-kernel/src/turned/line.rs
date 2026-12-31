// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines an outline is made of, in the plane of radius and height.

use glam::DVec2;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub(super) enum Line {
    Straight {
        a: DVec2,
        b: DVec2,
    },
    /// From the angle `from` on, by `span` (at most a turn).
    Arc {
        centre: DVec2,
        radius: f64,
        from: f64,
        span: f64,
    },
}

impl Line {
    /// The place at `t`, from 0 to 1.
    pub fn eval(&self, t: f64) -> DVec2 {
        match *self {
            Line::Straight { a, b } => a.lerp(b, t),
            Line::Arc {
                centre,
                radius,
                from,
                span,
            } => centre + DVec2::from_angle(from + span * t) * radius,
        }
    }

    pub fn normal(&self, t: f64) -> DVec2 {
        match *self {
            Line::Straight { a, b } => (b - a).perp().normalize_or_zero(),
            Line::Arc { from, span, .. } => DVec2::from_angle(from + span * t),
        }
    }

    pub fn ends(&self) -> [DVec2; 2] {
        [self.eval(0.0), self.eval(1.0)]
    }

    /// Where the angle `at` lies on an arc; `None`: beside it.
    fn along(from: f64, span: f64, at: f64) -> Option<f64> {
        let on = (at - from).rem_euclid(TAU);
        // Rounding may put the very beginning at the end of the turn.
        let on = if on > TAU - 1e-12 { 0.0 } else { on };
        (on <= span + 1e-12).then(|| (on / span).min(1.0))
    }

    /// Where the place nearest to `q` is.
    pub fn at_nearest(&self, q: DVec2) -> f64 {
        match *self {
            Line::Straight { a, b } => {
                let d = b - a;
                ((q - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0)
            }
            Line::Arc {
                centre, from, span, ..
            } => Self::along(from, span, (q - centre).to_angle()).unwrap_or_else(|| {
                let [a, b] = self.ends();
                f64::from(q.distance(b) < q.distance(a))
            }),
        }
    }

    pub fn nearest(&self, q: DVec2) -> (f64, DVec2) {
        let foot = self.eval(self.at_nearest(q));
        (foot.distance(q), foot)
    }

    /// Where on this one the two cross or touch.
    pub fn meets(&self, other: &Line) -> Vec<f64> {
        let on_other = |t: &f64| other.nearest(self.eval(*t)).0 <= 1e-7;
        let found: Vec<f64> = match (*self, *other) {
            (Line::Straight { a, b }, Line::Straight { a: c, b: d }) => {
                let (u, v) = (b - a, d - c);
                let turn = u.perp_dot(v);
                // Side by side: the ends tell all.
                if turn.abs() <= 1e-12 * u.length() * v.length() {
                    return Vec::new();
                }
                vec![(c - a).perp_dot(v) / turn]
            }
            (Line::Straight { a, b }, Line::Arc { centre, radius, .. }) => {
                on_circle(a, b - a, centre, radius).to_vec()
            }
            (Line::Arc { centre, radius, .. }, Line::Straight { a, b }) => {
                let places = on_circle(a, b - a, centre, radius);
                places.map(|t| self.at_nearest(a.lerp(b, t))).to_vec()
            }
            (
                Line::Arc { centre, radius, .. },
                Line::Arc {
                    centre: c,
                    radius: r,
                    ..
                },
            ) => {
                let way = c - centre;
                let d = way.length();
                if d <= 1e-12 {
                    return Vec::new();
                }
                let along = (d * d + radius * radius - r * r) / (2.0 * d);
                let up = (radius * radius - along * along).max(0.0).sqrt();
                let way = way / d;
                let at = |s: f64| centre + way * along + way.perp() * (s * up);
                vec![self.at_nearest(at(1.0)), self.at_nearest(at(-1.0))]
            }
        };
        let within = |t: &f64| (0.0..=1.0).contains(t);
        found
            .into_iter()
            .filter(|t| within(t) && on_other(t))
            .collect()
    }

    /// The least distance of the two, with its places on this and `other`.
    pub fn closest(&self, other: &Line) -> (f64, DVec2, DVec2) {
        let from = |t: f64| {
            let p = self.eval(t);
            let (d, q) = other.nearest(p);
            (d, p, q)
        };
        let to = |t: f64| {
            let q = other.eval(t);
            let (d, p) = self.nearest(q);
            (d, p, q)
        };
        // Where they cross; at an end of one; else square to both, which leads
        // through the middle of an arc.
        let mut all: Vec<_> = self.meets(other).into_iter().map(from).collect();
        all.extend([from(0.0), from(1.0), to(0.0), to(1.0)]);
        if let Line::Arc { centre, .. } = other {
            all.push(from(self.at_nearest(*centre)));
        }
        if let Line::Arc { centre, .. } = self {
            all.push(to(other.at_nearest(*centre)));
        }
        let none = (f64::INFINITY, DVec2::ZERO, DVec2::ZERO);
        all.into_iter()
            .fold(none, |best, x| if x.0 < best.0 { x } else { best })
    }

    /// How often the ray from `q` the way `way` goes through it.
    pub fn crossings(&self, q: DVec2, way: DVec2) -> usize {
        match *self {
            Line::Straight { a, b } => {
                let side = |p: DVec2| way.perp_dot(p - q) >= 0.0;
                if side(a) == side(b) {
                    return 0;
                }
                let d = b - a;
                let t = (a - q).perp_dot(d) / way.perp_dot(d);
                usize::from(t > 0.0)
            }
            Line::Arc {
                centre,
                radius,
                from,
                span,
            } => {
                let hits = on_circle(q, way, centre, radius);
                let on = |t: &&f64| {
                    let angle = (q + way * **t - centre).to_angle();
                    **t > 0.0 && Self::along(from, span, angle).is_some()
                };
                // One that only touches counts twice, or not at all.
                hits.iter().filter(on).count()
            }
        }
    }

    pub fn bounds(&self) -> (DVec2, DVec2) {
        let [a, b] = self.ends();
        let (mut lo, mut hi) = (a.min(b), a.max(b));
        if let Line::Arc {
            centre,
            radius,
            from,
            span,
        } = *self
        {
            for k in 0..4 {
                let at = f64::from(k) * 0.25 * TAU;
                if Self::along(from, span, at).is_some() {
                    let p = centre + DVec2::from_angle(at) * radius;
                    (lo, hi) = (lo.min(p), hi.max(p));
                }
            }
        }
        (lo, hi)
    }

    /// A lower bound of the distance from the box `lo`, `hi`; 0 where they may
    /// meet.
    pub fn from_box(&self, lo: DVec2, hi: DVec2) -> f64 {
        let Line::Straight { a, b } = *self else {
            let (centre, half) = ((lo + hi) / 2.0, (hi - lo).length() / 2.0);
            return (self.nearest(centre).0 - half).max(0.0);
        };
        // A straight line comes nearest to a box at an end of it, at a corner
        // of the box, or where it goes through a side.
        let corners = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
        let d = b - a;
        let mut enters = (0.0f64, 1.0f64);
        for k in 0..2 {
            if d[k].abs() < 1e-300 {
                if a[k] < lo[k] || a[k] > hi[k] {
                    enters = (1.0, 0.0);
                }
                continue;
            }
            let (s, t) = ((lo[k] - a[k]) / d[k], (hi[k] - a[k]) / d[k]);
            enters = (enters.0.max(s.min(t)), enters.1.min(s.max(t)));
        }
        if enters.0 <= enters.1 {
            return 0.0;
        }
        let to_box = |p: DVec2| (lo - p).max(p - hi).max(DVec2::ZERO).length();
        let near = corners.map(|c| self.nearest(c).0);
        let near = near.into_iter().fold(f64::INFINITY, f64::min);
        near.min(to_box(a)).min(to_box(b))
    }
}

/// Where `a + t d` is on the circle; NaN where it is not.
fn on_circle(a: DVec2, d: DVec2, centre: DVec2, radius: f64) -> [f64; 2] {
    let l = d.length();
    let foot = (centre - a).dot(d) / (l * l);
    let off = (a + d * foot).distance(centre);
    // Touching within rounding counts as touching.
    let square = radius * radius - off * off;
    let half = if square < -1e-9 * radius {
        f64::NAN
    } else {
        square.max(0.0).sqrt() / l
    };
    [foot - half, foot + half]
}
