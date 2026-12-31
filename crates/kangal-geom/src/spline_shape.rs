// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a 2D spline follows its points (docs/design/sketch-options.md):
//! through them, pulled by them as control points, or as a conic between two
//! of them; and the handles that set its direction and curvature at a point.

use crate::bspline::{BsplineCurve2, PointDerivatives};
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// What the points of a spline are to its curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum SplineForm {
    /// The curve passes through every point.
    #[default]
    Through,
    /// The points are the control points of a curve of this degree (lowered
    /// when there are too few): an open curve starts at the first and ends
    /// at the last along the first and last leg of their polygon.
    Control { degree: u32 },
    /// A conic from the first to the third point; the second is where the
    /// tangents of its ends meet. `rho` in (0, 1) is how far the curve
    /// reaches from the chord to that point: under 0.5 an ellipse, 0.5 a
    /// parabola, above it a hyperbola.
    Conic { rho: f64 },
}

/// A handle at a point of a [`SplineForm::Through`] spline: the curve leaves
/// the point towards `tip`. The longer the handle, the farther the curve
/// follows it; a third of the mean distance to the neighbouring points is
/// neutral.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplineHandle {
    /// The point, by its index in the spline's points.
    pub point: u32,
    pub tip: DVec2,
    /// The curvature there, 1/mm, positive turning left; absent: free.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curvature: Option<f64>,
}

/// The form and the handles of a spline. The default is the plain spline
/// through its points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SplineShape {
    #[serde(default, skip_serializing_if = "is_through")]
    pub form: SplineForm,
    /// At most one per point.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handles: Vec<SplineHandle>,
    /// How strongly each control point pulls the curve, by its index; `Control`
    /// only. Empty: 1 for every one, and so is one that is missing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weights: Vec<f64>,
}

fn is_through(form: &SplineForm) -> bool {
    *form == SplineForm::Through
}

/// The highest degree a control-point spline may ask for.
pub const MAX_CONTROL_DEGREE: u32 = 5;

/// The least and the greatest weight a control point may have.
pub const WEIGHTS: [f64; 2] = [0.01, 100.0];

/// The curve of a conic by its ends, the point their tangents meet in and
/// `rho` (see [`SplineForm::Conic`]).
pub fn conic(start: DVec2, apex: DVec2, end: DVec2, rho: f64) -> Option<BsplineCurve2> {
    if !(rho > 0.0 && rho < 1.0) || start.distance(end) < 1.0e-9 {
        return None;
    }
    let weights = vec![1.0, rho / (1.0 - rho), 1.0];
    BsplineCurve2::bezier(vec![start, apex, end], Some(weights)).ok()
}

/// The `rho` of the conic with these ends and apex that passes through `p`;
/// `None` when `p` is not inside their triangle.
pub fn rho_through(start: DVec2, apex: DVec2, end: DVec2, p: DVec2) -> Option<f64> {
    let whole = (apex - start).perp_dot(end - start);
    if whole.abs() < 1.0e-12 {
        return None;
    }
    // Barycentric coordinates; on the curve b² = 4 w² a c.
    let a = (apex - p).perp_dot(end - p) / whole;
    let c = (apex - start).perp_dot(p - start) / whole;
    let b = 1.0 - a - c;
    if !(a > 1.0e-9 && b > 1.0e-9 && c > 1.0e-9) {
        return None;
    }
    let w = b / (2.0 * (a * c).sqrt());
    Some(w / (1.0 + w))
}

impl SplineShape {
    pub fn is_default(&self) -> bool {
        is_through(&self.form) && self.handles.is_empty() && self.weights.is_empty()
    }

    /// The weight of control point `k`.
    pub fn weight(&self, k: usize) -> f64 {
        let w = self.weights.get(k).copied().unwrap_or(1.0);
        if w.is_finite() {
            w.clamp(WEIGHTS[0], WEIGHTS[1])
        } else {
            1.0
        }
    }

    /// Gives control point `k` of `n` the weight `w`; when all are 1 none is
    /// kept.
    pub fn set_weight(&mut self, k: usize, n: usize, w: f64) {
        let mut all: Vec<f64> = (0..n).map(|i| self.weight(i)).collect();
        if let Some(at) = all.get_mut(k) {
            *at = w.clamp(WEIGHTS[0], WEIGHTS[1]);
        }
        if all.iter().all(|w| *w == 1.0) {
            all.clear();
        }
        self.weights = all;
    }

    /// The handle at point `k`.
    pub fn handle(&self, k: usize) -> Option<&SplineHandle> {
        self.handles.iter().find(|h| h.point as usize == k)
    }

    /// The shape of the same spline moved by `f`, a motion, mirror or even
    /// scaling; `points` are the points before.
    pub fn mapped(&self, points: &[DVec2], f: impl Fn(DVec2) -> DVec2) -> SplineShape {
        let (o, x, y) = (f(DVec2::ZERO), f(DVec2::X), f(DVec2::Y));
        let scale = x.distance(o).max(1.0e-300);
        let turn = (x - o).perp_dot(y - o).signum();
        SplineShape {
            form: self.form,
            handles: self
                .handles
                .iter()
                .filter(|h| (h.point as usize) < points.len())
                .map(|h| SplineHandle {
                    point: h.point,
                    tip: f(h.tip),
                    curvature: h.curvature.map(|k| k * turn / scale),
                })
                .collect(),
            weights: self.weights.clone(),
        }
    }

    /// The curve of a spline of this shape that is not the plain one through
    /// its points. `ends` are directions set at the first and last point; a
    /// handle there goes before them. `None` when the points make no curve.
    pub fn curve(
        &self,
        points: &[DVec2],
        closed: bool,
        ends: [Option<DVec2>; 2],
    ) -> Option<BsplineCurve2> {
        match self.form {
            SplineForm::Conic { rho } => match *points {
                [start, apex, end] if !closed => conic(start, apex, end, rho),
                _ => None,
            },
            SplineForm::Control { degree } => {
                let weights = (!self.weights.is_empty())
                    .then(|| (0..points.len()).map(|k| self.weight(k)).collect());
                control_curve(points, closed, degree, weights)
            }
            SplineForm::Through => {
                let mut at = Vec::new();
                for k in 0..points.len() {
                    let natural = natural_handle(points, closed, k);
                    let end = match k {
                        _ if closed => None,
                        0 => ends[0],
                        _ if k + 1 == points.len() => ends[1],
                        _ => None,
                    };
                    let first = match (self.handle(k), end) {
                        (Some(h), _) => (h.tip - points[k]) / natural,
                        (None, Some(d)) => d.normalize_or_zero(),
                        (None, None) => continue,
                    };
                    let bend = self.handle(k).and_then(|h| h.curvature);
                    at.push(PointDerivatives {
                        point: k,
                        first,
                        second: bend.map(|b| first.perp() * b * first.length()),
                    });
                }
                BsplineCurve2::interpolate_with(points, closed, &at).ok()
            }
        }
    }
}

/// The length of a neutral handle at point `k`: a third of the mean distance
/// to its neighbours.
pub fn natural_handle(points: &[DVec2], closed: bool, k: usize) -> f64 {
    let n = points.len();
    let mut around = Vec::new();
    if n > 1 && k < n {
        if closed || k > 0 {
            around.push(points[k].distance(points[(k + n - 1) % n]));
        }
        if closed || k + 1 < n {
            around.push(points[k].distance(points[(k + 1) % n]));
        }
    }
    let mean = around.iter().sum::<f64>() / around.len().max(1) as f64;
    mean.max(1.0e-9) / 3.0
}

fn control_curve(
    points: &[DVec2],
    closed: bool,
    degree: u32,
    weights: Option<Vec<f64>>,
) -> Option<BsplineCurve2> {
    let n = points.len();
    if n < if closed { 3 } else { 2 } {
        return None;
    }
    // Control points may meet, but not all of them.
    if points.iter().all(|p| p.distance(points[0]) < 1.0e-9) {
        return None;
    }
    let p = (degree.clamp(1, MAX_CONTROL_DEGREE) as usize).min(n - 1);
    if closed {
        let knots: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
        return BsplineCurve2::periodic(p, &knots, points.to_vec(), weights).ok();
    }
    let spans = n - p;
    let mut knots = vec![0.0; p + 1];
    knots.extend((1..spans).map(|k| k as f64 / spans as f64));
    knots.extend(std::iter::repeat_n(1.0, p + 1));
    BsplineCurve2::new(p, knots, points.to_vec(), weights).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn a_conic_of_rho_half_is_a_parabola_and_the_circle_value_a_circle() {
        // y = x² / 40 from -20 to 20: the end tangents meet at (0, -10).
        let c = conic(v(-20.0, 10.0), v(0.0, -10.0), v(20.0, 10.0), 0.5).unwrap();
        for k in 0..=20 {
            let p = c.eval(k as f64 / 20.0);
            assert!((p.y - p.x * p.x / 40.0).abs() < 1e-12);
        }
        // A quarter circle of radius 10: rho = sqrt(2) - 1.
        let rho = 2.0f64.sqrt() - 1.0;
        let c = conic(v(10.0, 0.0), v(10.0, 10.0), v(0.0, 10.0), rho).unwrap();
        for k in 0..=20 {
            assert!((c.eval(k as f64 / 20.0).length() - 10.0).abs() < 1e-12);
        }
        assert!(conic(v(0.0, 0.0), v(1.0, 1.0), v(2.0, 0.0), 1.0).is_none());
    }

    #[test]
    fn rho_through_a_point_puts_the_conic_there() {
        let (s, a, e) = (v(0.0, 0.0), v(30.0, 40.0), v(80.0, 5.0));
        for p in [v(35.0, 20.0), v(20.0, 18.0), v(60.0, 14.0)] {
            let c = conic(s, a, e, rho_through(s, a, e, p).unwrap()).unwrap();
            let near = (0..=20_000)
                .map(|k| c.eval(k as f64 / 20_000.0).distance(p))
                .fold(f64::MAX, f64::min);
            assert!(near < 5e-3, "{near}");
        }
        assert!(rho_through(s, a, e, v(-5.0, 0.0)).is_none());
    }

    #[test]
    fn handles_follow_a_mirror_and_a_scale() {
        let points = [v(0.0, 0.0), v(20.0, 10.0), v(45.0, 0.0)];
        let shape = SplineShape {
            form: SplineForm::Through,
            handles: vec![SplineHandle {
                point: 1,
                tip: v(28.0, 12.0),
                curvature: Some(-0.08),
            }],
            ..Default::default()
        };
        let f = |p: DVec2| v(-2.0 * p.x, 2.0 * p.y);
        let before = shape.curve(&points, false, [None; 2]).unwrap();
        let after = shape
            .mapped(&points, f)
            .curve(&points.map(f), false, [None; 2])
            .unwrap();
        for k in 0..=50 {
            let t = k as f64 / 50.0;
            assert!(f(before.eval(t)).distance(after.eval(t)) < 1e-9);
        }
    }

    #[test]
    fn control_points_pull_the_curve() {
        let points = [v(0.0, 0.0), v(0.0, 20.0), v(40.0, 20.0), v(40.0, 0.0)];
        let shape = |degree| SplineShape {
            form: SplineForm::Control { degree },
            ..Default::default()
        };
        let c = shape(3).curve(&points, false, [None; 2]).unwrap();
        assert_eq!((c.start(), c.end()), (points[0], points[3]));
        // The Bezier curve's middle: (P0 + 3 P1 + 3 P2 + P3) / 8.
        assert!(c.eval(0.5).distance(v(20.0, 15.0)) < 1e-12);
        // The middle point twice as heavy: weights 1, 2, 1, 1 there.
        let mut heavy = shape(3);
        heavy.set_weight(1, 4, 2.0);
        let c = heavy.curve(&points, false, [None; 2]).unwrap();
        let middle = (points[0] + points[1] * 6.0 + points[2] * 3.0 + points[3]) / 11.0;
        assert!(c.eval(0.5).distance(middle) < 1e-12);
        heavy.set_weight(1, 4, 1.0);
        assert!(heavy.weights.is_empty());
        let ring = shape(2).curve(&points, true, [None; 2]).unwrap();
        assert!(ring.is_periodic() && ring.degree() == 2);
    }
}
