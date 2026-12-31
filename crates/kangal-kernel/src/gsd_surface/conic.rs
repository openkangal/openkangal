// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conic arc of one station of a conic sweep, in the plane of the
//! station (docs/design/gsd-depth.md §3). A conic has five freedoms: points
//! and tangents add up to five, or two points, two tangents and a parameter.
//!
//! The arc is the rational quadratic from the first point to the last. Its
//! middle control point is kept in homogeneous form, so end tangents that
//! are parallel (half an ellipse) need no special case.

use super::SurfError;
use crate::bspline::BsplineCurve;
use glam::{DVec2, DVec3};

/// A conic arc: `((1-t)² a + 2t(1-t) h + t² b) / w`, homogeneous.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Arc2 {
    a: DVec2,
    b: DVec2,
    h: DVec3,
}

fn hom(p: DVec2) -> DVec3 {
    p.extend(1.0)
}

impl Arc2 {
    pub fn eval(&self, t: f64) -> DVec2 {
        let s = 1.0 - t;
        let x = hom(self.a) * (s * s) + self.h * (2.0 * s * t) + hom(self.b) * (t * t);
        x.truncate() / x.z
    }

    /// Finite all along?
    fn sound(self) -> Option<Arc2> {
        (self.h.is_finite() && self.h.z > -1.0 + 1e-9).then_some(self)
    }

    /// Two points, their tangents and the parameter (0.5 a parabola, below
    /// an ellipse, above a hyperbola).
    pub fn tangents(a: DVec2, ta: DVec2, b: DVec2, tb: DVec2, parameter: f64) -> Option<Arc2> {
        let h = hom(a)
            .cross(ta.extend(0.0))
            .cross(hom(b).cross(tb.extend(0.0)));
        let size = a.distance(b);
        if h.z.abs() <= 1e-9 * ta.length() * tb.length() || size <= 0.0 {
            return None;
        }
        let apex = h.truncate() / h.z;
        // An apex on the chord makes no arc.
        if (b - a).perp_dot(apex - a).abs() <= 1e-9 * size * size {
            return None;
        }
        Arc2 {
            a,
            b,
            h: hom(apex) * (parameter / (1.0 - parameter)),
        }
        .sound()
    }

    /// Two points, their tangents and a point between.
    pub fn through(a: DVec2, ta: DVec2, x: DVec2, b: DVec2, tb: DVec2) -> Option<Arc2> {
        let la = hom(a).cross(ta.extend(0.0));
        let lb = hom(b).cross(tb.extend(0.0));
        let h = la.cross(lb).try_normalize()?;
        // x = α a + β h + γ b.
        let det = hom(a).dot(h.cross(hom(b)));
        if det.abs() <= 1e-12 * a.distance(b).max(1e-300) {
            return None;
        }
        let alpha = hom(x).dot(h.cross(hom(b))) / det;
        let beta = hom(a).dot(hom(x).cross(hom(b))) / det;
        let gamma = hom(a).dot(h.cross(hom(x))) / det;
        if alpha * gamma <= 0.0 {
            return None;
        }
        let weight = beta * alpha.signum() / (2.0 * (alpha * gamma).sqrt());
        Arc2 {
            a,
            b,
            h: h * weight,
        }
        .sound()
    }

    /// Five points in order, or four with the tangent at the first.
    pub fn fitted(points: &[DVec2], start: Option<DVec2>) -> Option<Arc2> {
        let n = points.len();
        let (a, b) = (points[0], points[n - 1]);
        // Scaled about the middle, so the equations are of one size.
        let mid = points.iter().copied().sum::<DVec2>() / n as f64;
        let size = points
            .iter()
            .map(|p| p.distance(mid))
            .fold(0.0, f64::max)
            .max(1e-300);
        let q: Vec<DVec2> = points.iter().map(|p| (*p - mid) / size).collect();
        // c0 x² + c1 xy + c2 y² + c3 x + c4 y + c5 = 0.
        let mut rows: Vec<[f64; 6]> = q
            .iter()
            .map(|p| [p.x * p.x, p.x * p.y, p.y * p.y, p.x, p.y, 1.0])
            .collect();
        if let Some(t) = start {
            let (p, t) = (q[0], t.normalize_or_zero());
            rows.push([
                2.0 * p.x * t.x,
                p.x * t.y + p.y * t.x,
                2.0 * p.y * t.y,
                t.x,
                t.y,
                0.0,
            ]);
        }
        let c = null_vector(rows)?;
        // Square to the gradient at a point of the conic: its tangent.
        let tangent = |p: DVec2| {
            let g = DVec2::new(
                2.0 * c[0] * p.x + c[1] * p.y + c[3],
                c[1] * p.x + 2.0 * c[2] * p.y + c[4],
            );
            g.perp().try_normalize()
        };
        let made = Arc2::through(a, tangent(q[0])?, points[1], b, tangent(q[n - 1])?)?;
        // The points between must follow each other on this one arc.
        let mut last = 0.0;
        for p in &points[1..n - 1] {
            let t = made.param(*p, 1e-6 * size)?;
            if t <= last {
                return None;
            }
            last = t;
        }
        Some(made)
    }

    /// Where the arc passes `p`, within `reach`.
    fn param(&self, p: DVec2, reach: f64) -> Option<f64> {
        let det = hom(self.a).dot(self.h.cross(hom(self.b)));
        if det.abs() <= 1e-300 {
            return None;
        }
        let alpha = hom(p).dot(self.h.cross(hom(self.b))) / det;
        let gamma = hom(self.a).dot(self.h.cross(hom(p))) / det;
        if alpha <= 0.0 || gamma <= 0.0 {
            return None;
        }
        let t = gamma.sqrt() / (alpha.sqrt() + gamma.sqrt());
        (self.eval(t).distance(p) <= reach).then_some(t)
    }
}

/// A conic arc of its own. Three points: from the first to the last, the second
/// where its end tangents meet, `parameter` as for a sweep. Five points: through
/// them in order. They must lie in one plane.
pub fn conic_curve(points: &[DVec3], parameter: f64) -> Result<BsplineCurve, SurfError> {
    let n = points.len();
    if !matches!(n, 3 | 5) || (n == 3 && !(parameter > 0.0 && parameter < 1.0)) {
        return Err(SurfError::ConicSpec);
    }
    let o = points[0];
    let x = (points[n - 1] - o)
        .try_normalize()
        .ok_or(SurfError::Degenerate)?;
    let off = |p: DVec3| (p - o) - x * (p - o).dot(x);
    let far = (points.iter().map(|p| off(*p)))
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .ok_or(SurfError::Empty)?;
    let y = far.try_normalize().ok_or(SurfError::Collinear)?;
    let z = x.cross(y);
    if points.iter().any(|p| (*p - o).dot(z).abs() > 1e-3) {
        return Err(SurfError::NotFlat);
    }
    let q: Vec<DVec2> = (points.iter())
        .map(|p| DVec2::new((*p - o).dot(x), (*p - o).dot(y)))
        .collect();
    let arc = if n == 3 {
        Arc2::tangents(q[0], q[1] - q[0], q[2], q[2] - q[1], parameter)
    } else {
        Arc2::fitted(&q, None)
    };
    let arc = arc.ok_or(SurfError::NoShape { at: 0.0 })?;
    // Halved, so that every weight is positive also past half an ellipse.
    let (a, b) = (hom(arc.a), hom(arc.b));
    let middle = (a + 2.0 * arc.h + b) / 4.0;
    let net = [a, 0.5 * (a + arc.h), middle, 0.5 * (arc.h + b), b];
    let lift = |h: &DVec3| o + x * (h.x / h.z) + y * (h.y / h.z);
    Ok(BsplineCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        net.iter().map(lift).collect(),
        Some(net.iter().map(|h| h.z).collect()),
    )?)
}

/// The one direction every row is square to (five rows, full pivoting).
fn null_vector(mut m: Vec<[f64; 6]>) -> Option<[f64; 6]> {
    if m.len() != 5 {
        return None;
    }
    let mut col: Vec<usize> = (0..6).collect();
    for k in 0..5 {
        let (r, c) = (k..5)
            .flat_map(|r| (k..6).map(move |c| (r, c)))
            .max_by(|x, y| m[x.0][col[x.1]].abs().total_cmp(&m[y.0][col[y.1]].abs()))?;
        m.swap(k, r);
        col.swap(k, c);
        let pivot = m[k][col[k]];
        if pivot.abs() <= 1e-12 {
            return None;
        }
        for r in k + 1..5 {
            let f = m[r][col[k]] / pivot;
            for c in &col[k..] {
                let v = m[k][*c];
                m[r][*c] -= f * v;
            }
        }
    }
    let mut x = [0.0; 6];
    x[col[5]] = 1.0;
    for k in (0..5).rev() {
        let sum: f64 = col[k + 1..].iter().map(|&c| m[k][c] * x[c]).sum();
        x[col[k]] = -sum / m[k][col[k]];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn on(t: f64) -> DVec2 {
        // An ellipse of half axes 5 and 2, turned and moved.
        DVec2::from_angle(0.4).rotate(DVec2::new(5.0 * t.cos(), 2.0 * t.sin()))
            + DVec2::new(3.0, -7.0)
    }

    fn along(t: f64) -> DVec2 {
        DVec2::from_angle(0.4).rotate(DVec2::new(-5.0 * t.sin(), 2.0 * t.cos()))
    }

    fn off(p: DVec2) -> f64 {
        let q = DVec2::from_angle(-0.4).rotate(p - DVec2::new(3.0, -7.0));
        (q.x / 5.0).powi(2) + (q.y / 2.0).powi(2) - 1.0
    }

    /// Each way of giving a conic finds the ellipse the points were taken
    /// from: half of it (parallel end tangents) and more than half.
    #[test]
    fn every_set_of_five_finds_the_ellipse() {
        for end in [1.0, PI, 4.0] {
            let p: Vec<DVec2> = (0..5).map(|k| on(end * f64::from(k) / 4.0)).collect();
            let arcs = [
                Arc2::through(p[0], along(0.0), p[1], p[4], along(end)),
                Arc2::fitted(&[p[0], p[1], p[3], p[4]], Some(along(0.0))),
                Arc2::fitted(&p, None),
            ];
            for (k, arc) in arcs.into_iter().enumerate() {
                let arc = arc.unwrap_or_else(|| panic!("case {k} to {end}"));
                for i in 0..=20 {
                    let q = arc.eval(f64::from(i) / 20.0);
                    assert!(off(q).abs() < 1e-8, "case {k} to {end}: {}", off(q));
                }
                assert!(arc.param(p[2], 1e-6).is_some(), "the middle is on the arc");
            }
        }
    }

    #[test]
    fn a_conic_of_its_own_goes_through_its_points() {
        let p = [(0.0, 0.0), (30.0, 40.0), (80.0, 0.0)].map(|(x, y)| DVec3::new(x, 5.0, y));
        // The weight 1.7 of the middle point is the parameter 1.7 / 2.7.
        let c = conic_curve(&p, 1.7 / 2.7).unwrap();
        let (s, t) = (0.7, 0.3);
        let (a, h, b) = (s * s, 2.0 * s * t * 1.7, t * t);
        let want = (p[0] * a + p[1] * h + p[2] * b) / (a + h + b);
        assert!(c.closest(want).1.distance(want) < 1e-9);
        // Five points of a circle, more than half of it.
        let on = |k: i32| {
            let t = 0.3 + f64::from(k) * 1.1;
            DVec3::new(5.0 + 7.0 * t.cos(), 2.0 + 7.0 * t.sin(), -4.0)
        };
        let round: Vec<DVec3> = (0..5).map(on).collect();
        let c = conic_curve(&round, 0.5).unwrap();
        for k in 0..=40 {
            let p = c.eval(f64::from(k) / 40.0);
            assert!((p.distance(DVec3::new(5.0, 2.0, -4.0)) - 7.0).abs() < 1e-9);
        }
        let bent = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z, DVec3::ONE];
        assert_eq!(conic_curve(&bent, 0.5), Err(SurfError::NotFlat));
    }

    #[test]
    fn a_parabola_has_the_parameter_one_half() {
        let (a, b) = (DVec2::new(-1.0, 1.0), DVec2::new(1.0, 1.0));
        let arc = Arc2::tangents(a, DVec2::new(1.0, -2.0), b, DVec2::new(1.0, 2.0), 0.5).unwrap();
        for i in 0..=10 {
            let q = arc.eval(f64::from(i) / 10.0);
            assert!((q.y - q.x * q.x).abs() < 1e-12, "{q}");
        }
        let flat = DVec2::X;
        assert!(Arc2::tangents(a, flat, b, flat, 0.5).is_none(), "no apex");
    }
}
