// SPDX-License-Identifier: AGPL-3.0-or-later
//! A curve of the meridian plane, in `(r, z)`: the hub, the casing or the
//! tip of the blades. A straight line stays a line (it turns to a cylinder
//! or a cone), anything else is one polynomial: what is laid out
//! along it stays smooth.

use glam::DVec2;
use kangal_kernel::bspline::BsplineCurve2;
use std::f64::consts::PI;
use std::sync::Arc;

/// Highest degree of a line.
const DEGREE_MAX: usize = 9;

/// Newton steps to the foot of a perpendicular; it converges in a few.
const STEPS: usize = 30;

/// The parameter runs from 0 to 1 along the whole curve; outside it the
/// curve goes on along its end tangent.
#[derive(Clone, Debug, PartialEq)]
pub enum Meridian {
    Line { a: DVec2, b: DVec2 },
    Curve(Arc<BsplineCurve2>),
}

impl Meridian {
    pub fn line(a: DVec2, b: DVec2) -> Meridian {
        Meridian::Line { a, b }
    }

    /// The polynomial with the values `point(t)` at `degree + 1` places from
    /// 0 to 1, crowded towards the ends where it would swing between them.
    pub fn polynomial(degree: u32, point: impl Fn(f64) -> DVec2) -> Option<Meridian> {
        let ts: Vec<f64> = (0..=degree)
            .map(|k| 0.5 - 0.5 * (PI * f64::from(k) / f64::from(degree)).cos())
            .collect();
        let points: Vec<DVec2> = ts.iter().map(|&t| point(t)).collect();
        BsplineCurve2::interpolate_at(&points, &ts, degree as usize, false)
            .ok()
            .map(|c| Meridian::Curve(Arc::new(c)))
    }

    /// Point and first two derivatives at `t`.
    pub fn at(&self, t: f64) -> [DVec2; 3] {
        match self {
            Meridian::Line { a, b } => [*a + (*b - *a) * t, *b - *a, DVec2::ZERO],
            Meridian::Curve(c) => {
                let inside = t.clamp(0.0, 1.0);
                let [p, d, dd] = bezier(c.points(), inside);
                if t == inside {
                    [p, d, dd]
                } else {
                    [p + d * (t - inside), d, DVec2::ZERO]
                }
            }
        }
    }

    pub fn point(&self, t: f64) -> DVec2 {
        self.at(t)[0]
    }

    /// The parameter of the point closest to `q`, searched from `near`.
    pub fn closest_from(&self, q: DVec2, near: f64) -> f64 {
        if let Meridian::Line { a, b } = self {
            let d = *b - *a;
            return (q - *a).dot(d) / d.length_squared();
        }
        let mut t = near;
        for _ in 0..STEPS {
            let [p, d, dd] = self.at(t);
            let e = p - q;
            let slope = d.length_squared() + e.dot(dd);
            // Where the curve bends away the plain step still goes downhill.
            let slope = if slope > 0.1 * d.length_squared() {
                slope
            } else {
                d.length_squared()
            };
            let step = (e.dot(d) / slope).clamp(-0.2, 0.2);
            t -= step;
            if step.abs() < 1e-13 {
                break;
            }
        }
        t
    }

    /// The parameter of the point closest to `q`.
    pub fn closest(&self, q: DVec2) -> f64 {
        let start = (0..=32)
            .map(|k| f64::from(k) / 32.0)
            .min_by(|a, b| {
                let far = |t: f64| self.point(t).distance_squared(q);
                far(*a).total_cmp(&far(*b))
            })
            .unwrap_or(0.0);
        self.closest_from(q, start)
    }

    /// Where the curve reaches the radius `r`, searched from its end.
    pub fn at_radius(&self, r: f64) -> Option<f64> {
        let mut t = 1.0;
        for _ in 0..STEPS {
            let [p, d, _] = self.at(t);
            if d.x.abs() < 1e-9 {
                return None;
            }
            let step = ((p.x - r) / d.x).clamp(-0.2, 0.2);
            t -= step;
            if step.abs() < 1e-15 {
                return Some(t);
            }
        }
        ((self.point(t).x - r).abs() < 1e-9).then_some(t)
    }

    /// The curve moved by `d(t)` to its left, seen along its run: away from
    /// the axis for a line that runs from the front to the back.
    pub fn shifted(&self, d: impl Fn(f64) -> f64) -> Option<Meridian> {
        if let (Meridian::Line { a, b }, true) = (self, d(0.0) == d(1.0)) {
            let by = (*b - *a).normalize_or_zero().perp() * d(0.0);
            return Some(Meridian::line(*a + by, *b + by));
        }
        self.offset(d)
    }

    /// As [`Meridian::shifted`], a curve even where it was a straight line: a
    /// few thousandths of the distance off, but smooth.
    pub fn offset(&self, d: impl Fn(f64) -> f64) -> Option<Meridian> {
        Meridian::polynomial(DEGREE_MAX as u32, |t| {
            let [p, d1, _] = self.at(t);
            p + d1.normalize_or_zero().perp() * d(t)
        })
    }

    /// The length between two parameters.
    pub fn length(&self, t0: f64, t1: f64) -> f64 {
        const CELLS: u32 = 64;
        let h = (t1 - t0) / f64::from(CELLS);
        (0..CELLS)
            .map(|k| self.at(t0 + h * (f64::from(k) + 0.5))[1].length() * h)
            .sum()
    }
}

/// Point and first two derivatives of the polynomial with these Bezier
/// points: what the kernel's splines give as well, much faster on one span.
/// A blade asks for them some million times.
fn bezier(points: &[DVec2], t: f64) -> [DVec2; 3] {
    let n = points.len() - 1;
    let mut q = [DVec2::ZERO; DEGREE_MAX + 1];
    q[..=n].copy_from_slice(points);
    let (mut first, mut second) = (DVec2::ZERO, DVec2::ZERO);
    for left in (1..=n).rev() {
        if left == 2 {
            second = (q[2] - q[1] * 2.0 + q[0]) * (n * (n - 1)) as f64;
        }
        if left == 1 {
            first = (q[1] - q[0]) * n as f64;
        }
        for k in 0..left {
            q[k] = q[k].lerp(q[k + 1], t);
        }
    }
    [q[0], first, second]
}

#[cfg(test)]
#[path = "meridian_tests.rs"]
mod tests;
