// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way an extrapolation takes out of a point, straight on, bending evenly
//! or ever less, or as the surface goes on, and how long it is up to a limit
//! (docs/design/gsd-offset-extrapolate-blend.md §2).

use super::extrapolate::Limit;
use super::own_way::{integral, Own};
use crate::bspline::BsplineCurve;
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::tol;
use crate::wireframe::{curve_section, faces_of, Piece};
use glam::DVec3;
use std::f64::consts::PI;
use std::sync::Arc;

/// Places a way without an exact curve is laid through.
const PLACES: usize = 33;

/// The way from `from` in the unit direction `along`, bending towards the
/// unit direction `aside` with the curvature `bend` (0: straight).
pub(super) struct Way<'a> {
    from: DVec3,
    along: DVec3,
    aside: DVec3,
    bend: f64,
    /// The bend goes down to nothing over this length, and on it is straight.
    fades: Option<f64>,
    /// Instead of all that: what goes on by itself.
    own: Option<Own<'a>>,
}

pub(super) fn way<'a>(from: DVec3, along: DVec3, aside: DVec3, bend: f64) -> Way<'a> {
    // One direction of bending for a circle with a positive radius.
    let turned = bend < 0.0;
    Way {
        from,
        along,
        aside: if turned { -aside } else { aside },
        bend: bend.abs(),
        fades: None,
        own: None,
    }
}

impl<'a> Way<'a> {
    /// The same way with its bend going down evenly to nothing at the length
    /// `over`.
    pub fn fading(self, over: f64) -> Way<'a> {
        Way {
            fades: Some(over),
            ..self
        }
    }

    /// The way `own` goes instead.
    pub fn by_itself(self, own: Own<'a>) -> Way<'a> {
        Way {
            own: Some(own),
            ..self
        }
    }

    /// Whether the way holds for the length `l`.
    pub fn holds(&self, l: f64) -> bool {
        let Some(own) = &self.own else {
            return true;
        };
        let t = own.after(l);
        (own.length(t) - l).abs() <= tol::LINEAR && own.tame(t)
    }

    /// The point after the length `s`.
    pub fn at(&self, s: f64) -> DVec3 {
        if let Some(own) = &self.own {
            let t = own.after(s);
            let (p, d) = own.eval(t);
            // Past its end straight on, to see how far a limit is.
            return p + d.normalize_or_zero() * (s - own.length(t)).max(0.0);
        }
        let k = self.bend;
        if let Some(over) = self.fades {
            let turned = |x: f64| k * (x - x * x / (2.0 * over));
            let step = |x: f64| {
                let (sin, cos) = turned(x).sin_cos();
                self.along * cos + self.aside * sin
            };
            let bent = s.min(over);
            let half = 0.5 * bent;
            return self.from
                + integral(0.0, half, step)
                + integral(half, bent, step)
                + step(over) * (s - bent);
        }
        if (k * s).abs() < 1e-9 {
            self.from + self.along * s + self.aside * (0.5 * k * s * s)
        } else {
            self.from + self.along * ((k * s).sin() / k) + self.aside * ((1.0 - (k * s).cos()) / k)
        }
    }

    /// The way up to the length `l` as a curve.
    pub fn piece(&self, l: f64) -> Piece {
        if let Some(exact) = self.own.as_ref().and_then(|own| own.piece(own.after(l))) {
            return exact;
        }
        if self.own.is_some() || (self.fades.is_some() && self.bend > 1e-9) {
            let ts: Vec<f64> = (0..PLACES)
                .map(|k| l * k as f64 / (PLACES - 1) as f64)
                .collect();
            let points: Vec<DVec3> = ts.iter().map(|&t| self.at(t)).collect();
            if let Ok(c) = BsplineCurve::interpolate_at(&points, &ts, 3, false) {
                return (Curve::Bspline(Arc::new(c)), [0.0, l]);
            }
        }
        if self.bend <= 1e-9 {
            let line = Line {
                origin: self.from,
                dir: self.along,
            };
            return (Curve::Line(line), [0.0, l]);
        }
        let radius = 1.0 / self.bend;
        let circle = Circle {
            center: self.from + self.aside * radius,
            x: -self.aside,
            y: self.along,
            radius,
        };
        (Curve::Circle(circle), [0.0, l / radius])
    }
}

/// How long the way is up to the limit; `None` when it does not get there.
pub(super) fn reach(limit: &Limit, way: &Way) -> Option<f64> {
    match limit {
        Limit::Length(l) => Some(*l),
        Limit::UpTo(plane) => to_plane(plane, way),
        Limit::UpToSheet(sheet) => {
            // Past everything of the sheet, and at most half a turn.
            let far = (sheet.vertices.iter())
                .map(|v| v.distance(way.from))
                .fold(1.0, f64::max);
            let bend = if way.fades.is_some() || way.own.is_some() {
                0.0
            } else {
                way.bend
            };
            let most = (4.0 * far).min(PI / bend.max(1e-9));
            let (curve, [a, b]) = way.piece(most);
            let met = curve_section(&[(curve.clone(), [a, b])], &faces_of(sheet)).ok()?;
            let ends = met.curves.iter().map(|c| c.0.eval(c.1[0]));
            let scale = most / (b - a);
            (met.points.iter().copied().chain(ends))
                .map(|p| (curve.project_in(p, a, b) - a) * scale)
                .filter(|s| *s > tol::LINEAR)
                .min_by(f64::total_cmp)
        }
    }
}

/// The straight estimate, then bisection on the way.
fn to_plane(plane: &Plane, way: &Way) -> Option<f64> {
    let n = plane.normal();
    let g = |s: f64| (way.at(s) - plane.origin).dot(n);
    let g0 = g(0.0);
    let along = way.along.dot(n);
    if along.abs() < 1e-9 || -g0 / along <= tol::LINEAR {
        return None;
    }
    let (mut lo, mut hi) = (0.0, -g0 / along);
    let mut grow = 0;
    while g(hi).signum() == g0.signum() {
        hi *= 2.0;
        grow += 1;
        if grow > 20 {
            return None;
        }
    }
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if g(mid).signum() == g0.signum() {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(0.5 * (lo + hi))
}
