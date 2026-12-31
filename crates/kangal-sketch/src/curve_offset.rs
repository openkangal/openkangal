// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offsets of free curves (sketch splines, ellipses and elliptic arcs;
//! docs/design/spline.md, "Offset").
//!
//! The offset of a cubic spline or an ellipse is not a spline or an ellipse,
//! so the copy is a spline through points of the exact offset, refined until
//! it stays within [`TOLERANCE`] of it.

use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_kernel::bspline::BsplineCurve2;

/// How far the fitted spline may stray from the exact offset, mm.
pub const TOLERANCE: f64 = 1.0e-3;

/// The most points a fitted offset may have.
const MAX_POINTS: usize = 240;

/// A curve with a B-spline form, addressed by its parameter. An open curve
/// runs on straight along its end tangents beyond its ends.
pub struct FreeCurve {
    curve: BsplineCurve2,
    pub closed: bool,
    /// The directions a spline has been given at its ends.
    ends: [Option<DVec2>; 2],
}

impl FreeCurve {
    pub fn new(curve: BsplineCurve2, closed: bool) -> FreeCurve {
        FreeCurve {
            curve,
            closed,
            ends: [None; 2],
        }
    }

    /// The free curve of a spline, ellipse or elliptic arc; `None` for other
    /// curves and collapsed ones.
    pub fn of(curve: &SketchEntity) -> Option<FreeCurve> {
        if !matches!(
            curve,
            SketchEntity::Spline { .. } | SketchEntity::Ellipse { .. }
        ) {
            return None;
        }
        let ends = match *curve {
            SketchEntity::Spline {
                closed: false,
                start_tangent,
                end_tangent,
                ..
            } => [start_tangent, end_tangent],
            _ => [None; 2],
        };
        Some(FreeCurve {
            ends,
            ..Self::new(curve.exact_curve()?, curve.is_closed_curve())
        })
    }

    /// The length of the whole curve.
    pub fn length(&self) -> f64 {
        self.curve.length()
    }

    pub fn domain(&self) -> [f64; 2] {
        self.curve.domain()
    }

    fn wrap(&self, t: f64) -> f64 {
        let [a, b] = self.domain();
        if self.closed {
            a + (t - a).rem_euclid(b - a)
        } else {
            t.clamp(a, b)
        }
    }

    pub fn point(&self, t: f64) -> DVec2 {
        let w = self.wrap(t);
        let p = self.curve.eval(w);
        if self.closed || w == t {
            p
        } else {
            p + self.curve.d1(w) * (t - w)
        }
    }

    pub fn derivative(&self, t: f64) -> DVec2 {
        self.curve.d1(self.wrap(t))
    }

    pub fn tangent(&self, t: f64) -> DVec2 {
        self.derivative(t).normalize_or_zero()
    }

    /// The point `d` to the left of the curve's own direction at `t`.
    pub fn offset_point(&self, t: f64, d: f64) -> DVec2 {
        self.point(t) + self.tangent(t).perp() * d
    }

    /// Signed curvature at `t` (positive turning left).
    pub fn curvature(&self, t: f64) -> f64 {
        let [_, d1, d2] = self.curve.ders(self.wrap(t));
        let n = d1.length();
        if n < 1.0e-12 {
            0.0
        } else {
            d1.perp_dot(d2) / (n * n * n)
        }
    }

    /// Parameters that cut the curve into pieces on which it is one
    /// polynomial, each split in `per` equal parts.
    pub fn samples(&self, t0: f64, t1: f64, per: usize) -> Vec<f64> {
        let [a, b] = self.domain();
        let mut knots = vec![t0];
        let mut breaks = self.curve.breaks();
        if self.closed {
            let again: Vec<f64> = breaks.iter().map(|k| k + (b - a)).collect();
            breaks.extend(again);
        }
        breaks.sort_by(f64::total_cmp);
        for k in breaks {
            if k > t0 + 1.0e-9 && k < t1 - 1.0e-9 && k > knots[knots.len() - 1] + 1.0e-9 {
                knots.push(k);
            }
        }
        knots.push(t1);
        let mut out = vec![t0];
        for w in knots.windows(2) {
            for i in 1..=per {
                out.push(w[0] + (w[1] - w[0]) * i as f64 / per as f64);
            }
        }
        out
    }

    /// The parameter of the point of the curve (or of its straight run-on)
    /// nearest to `p`.
    pub fn project(&self, p: DVec2) -> f64 {
        let [a, b] = self.domain();
        let ts = self.samples(a, b, 8);
        let mut t = ts
            .iter()
            .copied()
            .min_by(|x, y| {
                self.point(*x)
                    .distance_squared(p)
                    .total_cmp(&self.point(*y).distance_squared(p))
            })
            .unwrap_or(a);
        for _ in 0..40 {
            let w = self.wrap(t);
            let [c, d1, d2] = self.curve.ders(w);
            let outside = !self.closed && w != t;
            let c = if outside { c + d1 * (t - w) } else { c };
            let f = (c - p).dot(d1);
            let mut df = d1.length_squared() + if outside { 0.0 } else { (c - p).dot(d2) };
            if df <= 1.0e-12 {
                df = d1.length_squared().max(1.0e-12);
            }
            let step = (f / df).clamp(-(b - a) / 8.0, (b - a) / 8.0);
            t -= step;
            if step.abs() < 1.0e-13 * (b - a).max(1.0) {
                break;
            }
        }
        if self.closed {
            self.wrap(t)
        } else {
            t
        }
    }

    /// The spline through the offset at distance `d` (to the left) over
    /// `t0..t1` (ignored for a closed curve, which is offset whole). Fails
    /// where the offset would fold back on itself (the distance reaches the
    /// radius of curvature) or cannot be fitted.
    pub fn offset(&self, d: f64, t0: f64, t1: f64) -> Result<SketchEntity, &'static str> {
        let [a, b] = self.domain();
        let (t0, t1) = if self.closed { (a, b) } else { (t0, t1) };
        if !(t1 - t0 > 1.0e-9) {
            return Err("err_offset_chain");
        }
        for t in self.samples(t0, t1, 24) {
            if d * self.curvature(t) >= 1.0 - 1.0e-6 {
                return Err("err_offset_fold");
            }
        }
        let ends = if self.closed {
            Ends::Closed
        } else {
            Ends::Open([t0, t1].map(|t| Some(self.tangent(t))))
        };
        self.fit(d, t0, t1, ends, 2)
    }

    /// The open spline that follows the curve from `t0` to `t1` (on a closed
    /// curve `t1` may run past the end): what trimming leaves of it.
    pub fn part(&self, t0: f64, t1: f64) -> Result<SketchEntity, &'static str> {
        self.copy(t0, t1, false)
    }

    /// The spline that follows the curve from `t0` to `t1`, `closed` when
    /// that is one whole turn of a closed curve. Only an end of the curve
    /// itself keeps the direction given to it: the solver clears any other
    /// end tangent (`spline::apply_tangents`), so the fit must hold without.
    pub fn copy(&self, t0: f64, t1: f64, closed: bool) -> Result<SketchEntity, &'static str> {
        let [a, b] = self.domain();
        let eps = 1.0e-9 * (b - a);
        let ends = Ends::Open([
            self.ends[0].filter(|_| (t0 - a).abs() <= eps),
            self.ends[1].filter(|_| (t1 - b).abs() <= eps),
        ]);
        self.fit(0.0, t0, t1, if closed { Ends::Closed } else { ends }, 1)
    }

    /// The spline through the offset `d` over `t0..t1`, starting from `per`
    /// points a span and refined where it strays.
    fn fit(
        &self,
        d: f64,
        t0: f64,
        t1: f64,
        ends: Ends,
        per: usize,
    ) -> Result<SketchEntity, &'static str> {
        let (closed, [start_tangent, end_tangent]) = match ends {
            Ends::Closed => (true, [None; 2]),
            Ends::Open(tangents) => (false, tangents),
        };
        let mut ts = self.samples(t0, t1, per);
        // The curve itself needs no more than its own points.
        if ts.len() < if d == 0.0 { 4 } else { 7 } {
            ts = self.samples(t0, t1, 3 * per);
        }
        loop {
            let mut points: Vec<DVec2> = ts.iter().map(|&t| self.offset_point(t, d)).collect();
            if closed {
                points.pop();
            }
            let made = SketchEntity::Spline {
                points,
                closed,
                start_tangent,
                end_tangent,
                shape: Default::default(),
            };
            let fit = FreeCurve::of(&made).ok_or("err_offset_chain")?;
            // Spans of the fit that stray from the exact offset.
            let mut extra = Vec::new();
            for w in ts.windows(2) {
                let bad = [0.25, 0.5, 0.75].iter().any(|f| {
                    let q = self.offset_point(w[0] + (w[1] - w[0]) * f, d);
                    let s = fit.project(q);
                    fit.point(s).distance(q) > TOLERANCE
                });
                if bad {
                    extra.push((w[0] + w[1]) / 2.0);
                }
            }
            if extra.is_empty() {
                return Ok(made);
            }
            if ts.len() + extra.len() > MAX_POINTS {
                return Err("err_offset_fit");
            }
            ts.extend(extra);
            ts.sort_by(f64::total_cmp);
        }
    }
}

/// How a fitted spline ends: it closes on itself, or it is open with these
/// directions at its ends.
enum Ends {
    Closed,
    Open([Option<DVec2>; 2]),
}

/// The signed area inside a closed free curve: positive when it runs
/// counter-clockwise.
pub fn turning_area(curve: &FreeCurve) -> f64 {
    let [a, b] = curve.domain();
    let pts: Vec<DVec2> = curve
        .samples(a, b, 8)
        .into_iter()
        .map(|t| curve.point(t))
        .collect();
    kangal_kernel::profile::area(&pts)
}

#[cfg(test)]
#[path = "curve_offset_tests.rs"]
mod tests;
