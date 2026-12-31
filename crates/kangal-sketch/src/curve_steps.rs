// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lengths along a sketch curve: points at equal steps, for equidistant
//! points and patterns along a curve (docs/design/sketch-options.md).

use crate::curve_offset::FreeCurve;
use crate::geom2;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// A curve run through by its length.
pub struct Run {
    curve: SketchEntity,
    /// An ellipse or a spline: the curve and (parameter, length up to there).
    free: Option<(FreeCurve, Vec<(f64, f64)>)>,
    length: f64,
    closed: bool,
}

/// The length of `c` over a short piece, by three Gauss points.
fn piece(c: &FreeCurve, a: f64, b: f64) -> f64 {
    let (m, h) = (0.5 * (a + b), 0.5 * (b - a));
    let x = 0.6_f64.sqrt() * h;
    let speed = |t: f64| c.derivative(t).length();
    h * (5.0 * speed(m - x) + 8.0 * speed(m) + 5.0 * speed(m + x)) / 9.0
}

impl Run {
    /// `None` for a point and a collapsed curve.
    pub fn of(curve: &SketchEntity) -> Option<Run> {
        let (free, length) = match curve {
            SketchEntity::Point { .. } => return None,
            SketchEntity::Line { a, b } => (None, a.distance(*b)),
            SketchEntity::Circle { .. } | SketchEntity::Arc { .. } => {
                let (_, r) = geom2::circle_of(curve)?;
                (None, r * geom2::param_span(curve))
            }
            _ => {
                let c = FreeCurve::of(curve)?;
                let [t0, t1] = c.domain();
                let ts = c.samples(t0, t1, 32);
                let mut table = vec![(t0, 0.0)];
                let mut sum = 0.0;
                for w in ts.windows(2) {
                    sum += piece(&c, w[0], w[1]);
                    table.push((w[1], sum));
                }
                (Some((c, table)), sum)
            }
        };
        (length > 1.0e-9).then(|| Run {
            closed: curve.is_closed_curve(),
            curve: curve.clone(),
            free,
            length,
        })
    }

    pub fn length(&self) -> f64 {
        self.length
    }

    pub fn closed(&self) -> bool {
        self.closed
    }

    /// The parameter at length `s`.
    fn param(&self, s: f64) -> f64 {
        let s = if self.closed {
            s.rem_euclid(self.length)
        } else {
            s
        };
        let Some((c, table)) = &self.free else {
            return s / self.length * geom2::param_span(&self.curve);
        };
        let k = table
            .partition_point(|(_, l)| *l < s)
            .clamp(1, table.len() - 1);
        let ((a, la), (b, lb)) = (table[k - 1], table[k]);
        // From the straight guess to the length wanted.
        let mut t = a + (b - a) * (s - la) / (lb - la).max(1.0e-300);
        for _ in 0..8 {
            let off = la + piece(c, a, t) - s;
            let speed = c.derivative(t).length();
            if speed <= 1.0e-12 || off.abs() <= 1.0e-12 * self.length {
                break;
            }
            t = (t - off / speed).clamp(a.min(b), a.max(b));
        }
        t
    }

    /// The point at length `s` from the start; past an end of an open curve
    /// there is none.
    pub fn at(&self, s: f64) -> Option<DVec2> {
        let slack = 1.0e-9 * self.length;
        if !self.closed && !(-slack..=self.length + slack).contains(&s) {
            return None;
        }
        let t = self.param(s);
        Some(match &self.free {
            Some((c, _)) => c.point(t),
            None => geom2::point_at(&self.curve, t),
        })
    }

    /// The direction the curve runs at length `s`.
    pub fn direction(&self, s: f64) -> DVec2 {
        let t = self.param(s);
        match (&self.free, &self.curve) {
            (Some((c, _)), _) => c.tangent(t),
            (None, SketchEntity::Line { a, b }) => (*b - *a).normalize_or_zero(),
            (None, curve) => geom2::circle_of(curve).map_or(DVec2::ZERO, |(center, _)| {
                (geom2::point_at(curve, t) - center)
                    .perp()
                    .normalize_or_zero()
            }),
        }
    }

    /// The length up to the point of the curve nearest to `p`.
    pub fn nearest(&self, p: DVec2) -> f64 {
        let Some((c, table)) = &self.free else {
            let span = geom2::param_span(&self.curve);
            let u = geom2::param(&self.curve, geom2::nearest_point(&self.curve, p));
            return (u / span * self.length).clamp(0.0, self.length);
        };
        let [t0, t1] = c.domain();
        let t = c.project(p).clamp(t0, t1);
        let k = table
            .partition_point(|(u, _)| *u < t)
            .clamp(1, table.len() - 1);
        let (a, la) = table[k - 1];
        la + piece(c, a, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    #[test]
    fn lines_arcs_and_circles_are_run_by_their_length() {
        let line = Run::of(&SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(30.0, 40.0),
        })
        .unwrap();
        assert_eq!(line.length(), 50.0);
        assert!(line.at(10.0).unwrap().distance(v(6.0, 8.0)) < 1e-12);
        assert!(line.at(50.1).is_none());
        assert!((line.nearest(v(6.0, 8.0)) - 10.0).abs() < 1e-12);
        let half = Run::of(&SketchEntity::Arc {
            center: v(0.0, 0.0),
            start: v(10.0, 0.0),
            end: v(-10.0, 0.0),
        })
        .unwrap();
        assert!((half.length() - 10.0 * PI).abs() < 1e-9);
        assert!(half.at(5.0 * PI).unwrap().distance(v(0.0, 10.0)) < 1e-9);
        assert!(half.direction(5.0 * PI).distance(v(-1.0, 0.0)) < 1e-9);
        let round = Run::of(&SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 2.0,
        })
        .unwrap();
        assert!(round.at(TAU * 2.0 * 1.25).unwrap().distance(v(0.0, 2.0)) < 1e-9);
    }

    /// Ramanujan's second series is good to 1e-9 for this ellipse.
    #[test]
    fn an_ellipse_has_its_perimeter_and_its_points_lie_at_equal_steps() {
        let e = SketchEntity::Ellipse {
            center: v(0.0, 0.0),
            major: v(5.0, 0.0),
            minor: 3.0,
            arc: None,
        };
        let run = Run::of(&e).unwrap();
        let h = (2.0_f64 / 8.0).powi(2);
        let exact = PI * 8.0 * (1.0 + 3.0 * h / (10.0 + (4.0 - 3.0 * h).sqrt()));
        assert!(
            (run.length() - exact).abs() < 1e-5,
            "{} {exact}",
            run.length()
        );
        for k in 0..12 {
            let s = run.length() * f64::from(k) / 12.0;
            let p = run.at(s).unwrap();
            assert!(((p.x / 5.0).powi(2) + (p.y / 3.0).powi(2) - 1.0).abs() < 1e-6);
            let back = run.nearest(p);
            let off = (back - s).rem_euclid(run.length());
            assert!(off.min(run.length() - off) < 1e-6, "{k}: {s} {back}");
        }
    }
}
