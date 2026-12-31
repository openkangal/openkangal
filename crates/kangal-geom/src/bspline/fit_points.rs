// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves through many points (docs/design/table-curve.md): the cubic
//! through all of them, with a direction at none, one or both ends, and the
//! smoother one that stays within a tolerance of them.
//!
//! The smooth one is a least-squares spline (`space.rs`) with few knots at
//! first; a span with a point farther off than the tolerance is halved among
//! its points and the fit is made again. Where the points of a span are too
//! few to halve them the curve goes through every point instead: that is
//! always within the tolerance.

use super::fit::chord_params;
use super::space::{KnotSpace, Projector};
use super::{Approximation, Bspline, BsplineError, Vector, H};

/// Spans of the first try.
const FIRST_SPANS: usize = 2;
const FIRST_SPANS_CLOSED: usize = 6;
/// Points a span keeps when it is halved.
const LEAST: usize = 3;

impl<P: Vector> Bspline<P> {
    /// The cubic through `points`, leaving the first along `ends[0]` and
    /// reaching the last along `ends[1]` where they are given (directions of
    /// any length; not for a closed curve). The systems are banded, so many
    /// points are no matter.
    pub fn through_points(
        points: &[P],
        closed: bool,
        ends: [Option<P>; 2],
    ) -> Result<Self, BsplineError> {
        if points.iter().any(|p| !p.finite()) {
            return Err(BsplineError::NotFinite);
        }
        let (pts, u) = params(points, closed)?;
        let free = Bspline::interpolate_at(&pts, &u, 3, closed)?;
        if closed || ends.iter().all(Option::is_none) {
            return Ok(free);
        }
        // The speed of the free curve is about the length of the chords.
        let speed = chords(&pts);
        let slope = |given: Option<P>, t: f64| match given {
            Some(d) => unit(d).map(|d| d * speed),
            None => Ok(free.d1(t)),
        };
        let ends = [slope(ends[0], u[0])?, slope(ends[1], u[u.len() - 1])?];
        Bspline::interpolate_clamped(&pts, &u, ends)
    }

    /// A cubic with few knots that passes every point within `tolerance`;
    /// an open one begins and ends at the first and the last. `samples` of
    /// the answer are its knots.
    pub fn smoothed_points(
        points: &[P],
        closed: bool,
        ends: [Option<P>; 2],
        tolerance: f64,
    ) -> Result<Approximation<P>, BsplineError> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(BsplineError::BadParameter);
        }
        if points.iter().any(|p| !p.finite()) {
            return Err(BsplineError::NotFinite);
        }
        let all = |points: &[P]| {
            let curve = Bspline::through_points(points, closed, ends)?;
            Ok(Approximation {
                samples: curve.breaks(),
                curve,
                deviation: 0.0,
            })
        };
        let (pts, u) = params(points, closed)?;
        let first = if closed {
            FIRST_SPANS_CLOSED
        } else {
            FIRST_SPANS
        };
        if pts.len() < (LEAST + 1) * first {
            return all(points);
        }
        let ends = match ends {
            [a, b] => [a.map(unit).transpose()?, b.map(unit).transpose()?],
        };
        let values: Vec<[f64; 4]> = pts.iter().map(|p| H { p: *p, w: 0.0 }.coords()).collect();
        // The places of the breaks among the points: a break lies between
        // point `k - 1` and point `k`.
        let mut cuts: Vec<usize> = (1..first).map(|k| k * pts.len() / first).collect();
        loop {
            let breaks = breaks(&u, &cuts);
            let Ok(curve) = fitted(&breaks, &u[..pts.len()], &values, closed, ends) else {
                return all(points);
            };
            let off = distances(&curve, &pts, &u);
            let deviation = off.iter().copied().fold(0.0, f64::max);
            if deviation <= tolerance {
                return Ok(Approximation {
                    curve,
                    samples: breaks,
                    deviation,
                });
            }
            let mut next = Vec::with_capacity(2 * cuts.len() + 1);
            let bounds: Vec<usize> = std::iter::once(0)
                .chain(cuts.iter().copied())
                .chain([pts.len()])
                .collect();
            for w in bounds.windows(2) {
                if w[0] > 0 {
                    next.push(w[0]);
                }
                if off[w[0]..w[1]].iter().all(|d| *d <= tolerance) {
                    continue;
                }
                if w[1] - w[0] < 2 * LEAST {
                    return all(points);
                }
                next.push((w[0] + w[1]) / 2);
            }
            cuts = next;
        }
    }
}

/// The distinct points and their parameters over `[0, 1]`; a closed curve
/// may or may not name its first point again at the end.
fn params<P: Vector>(points: &[P], closed: bool) -> Result<(Vec<P>, Vec<f64>), BsplineError> {
    let needed = if closed { 3 } else { 2 };
    let mut ring = points.to_vec();
    if closed && ring.len() > 1 && (ring[0] - ring[ring.len() - 1]).norm() <= crate::tol::LINEAR {
        ring.pop();
    }
    if ring.len() < needed {
        return Err(BsplineError::TooFewFitPoints {
            found: ring.len(),
            needed,
        });
    }
    if closed {
        ring.push(ring[0]);
    }
    chord_params(&ring, closed)
}

fn chords<P: Vector>(points: &[P]) -> f64 {
    points.windows(2).map(|w| (w[1] - w[0]).norm()).sum()
}

fn unit<P: Vector>(d: P) -> Result<P, BsplineError> {
    let l = d.norm();
    if l.is_finite() && l > 0.0 {
        Ok(d / l)
    } else {
        Err(BsplineError::BadTangent)
    }
}

/// The breaks in the middle between the points beside each cut.
fn breaks(u: &[f64], cuts: &[usize]) -> Vec<f64> {
    let mut out = vec![u[0]];
    out.extend(cuts.iter().map(|&k| 0.5 * (u[k - 1] + u[k])));
    out.push(u[u.len() - 1]);
    out
}

fn fitted<P: Vector>(
    breaks: &[f64],
    u: &[f64],
    values: &[[f64; 4]],
    closed: bool,
    ends: [Option<P>; 2],
) -> Result<Bspline<P>, BsplineError> {
    let space = KnotSpace::new(3, breaks.to_vec(), vec![1; breaks.len()], closed)?;
    let made = Projector::new(&space, u)?.apply(values);
    let mut pts: Vec<P> = made.iter().map(|c| P::from_coords(&c[..P::DIM])).collect();
    if pts.iter().any(|p| !p.finite()) {
        return Err(BsplineError::Singular);
    }
    if closed {
        return Bspline::periodic(3, breaks, pts, None);
    }
    // The curve leaves an end towards the control point next to it: that one
    // is laid onto the direction.
    let n = pts.len();
    if let Some(d) = ends[0] {
        let along = (pts[1] - pts[0]).dot(d);
        if along <= 0.0 {
            return Err(BsplineError::BadTangent);
        }
        pts[1] = pts[0] + d * along;
    }
    if let Some(d) = ends[1] {
        let along = (pts[n - 1] - pts[n - 2]).dot(d);
        if along <= 0.0 {
            return Err(BsplineError::BadTangent);
        }
        pts[n - 2] = pts[n - 1] - d * along;
    }
    Bspline::new(3, space.knots(), pts, None)
}

/// How far each point lies from the curve, looked for near its parameter.
fn distances<P: Vector>(curve: &Bspline<P>, pts: &[P], u: &[f64]) -> Vec<f64> {
    let last = u.len() - 1;
    let near = |(k, p): (usize, &P)| {
        let (lo, hi) = (u[k.saturating_sub(1)], u[(k + 1).min(last)]);
        let t = curve.refine_min(*p, u[k], lo, hi);
        let at = |t: f64| (curve.eval(t) - *p).norm();
        at(t).min(at(u[k]))
    };
    pts.iter().enumerate().map(near).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec2, DVec3};
    use std::f64::consts::TAU;

    #[test]
    fn many_points_are_all_met_with_the_directions_at_the_ends() {
        let at = |t: f64| DVec2::new(100.0 * t, 8.0 * (7.0 * t).sin());
        let points: Vec<DVec2> = (0..=3000).map(|k| at(k as f64 / 3000.0)).collect();
        let (up, down) = (DVec2::new(1.0, 3.0), DVec2::new(1.0, -1.0));
        let c = Bspline::through_points(&points, false, [Some(up), Some(down)]).unwrap();
        for p in &points {
            assert!(c.closest(*p).1.distance(*p) < 1e-7);
        }
        let end = c.domain()[1];
        assert!(c.d1(0.0).angle_to(up).abs() < 1e-9);
        assert!(c.d1(end).angle_to(down).abs() < 1e-9);
        // One end alone: the other is as without any.
        let one = Bspline::through_points(&points, false, [Some(up), None]).unwrap();
        assert!(one.d1(0.0).angle_to(up).abs() < 1e-9);
        let free = Bspline::through_points(&points, false, [None, None]).unwrap();
        assert!(one.d1(end).angle_to(free.d1(end)).abs() < 1e-9);
    }

    /// A small shake that is the same in every run.
    fn shake(k: usize) -> f64 {
        ((k * 7919 % 1009) as f64 / 1009.0 - 0.5) * 2.0
    }

    #[test]
    fn measured_points_are_smoothed_within_the_tolerance() {
        let points: Vec<DVec3> = (0..400)
            .map(|k| {
                let t = k as f64 / 399.0;
                let y = 12.0 * (3.0 * t).sin() + 0.02 * shake(k);
                DVec3::new(80.0 * t, y, 5.0 * t * t)
            })
            .collect();
        let made = Bspline::smoothed_points(&points, false, [None, None], 0.05).unwrap();
        assert!(made.deviation <= 0.05);
        assert!(
            made.curve.points().len() < 30,
            "{}",
            made.curve.points().len()
        );
        for p in &points {
            assert!(made.curve.closest(*p).1.distance(*p) <= 0.05 + 1e-9);
        }
        assert_eq!(made.curve.start(), points[0]);
        // Finer than the shake: more knots, still within.
        let fine = Bspline::smoothed_points(&points, false, [None, None], 0.004).unwrap();
        assert!(fine.deviation <= 0.004);
        assert!(fine.curve.points().len() > made.curve.points().len());
    }

    #[test]
    fn a_closed_smooth_curve_is_periodic_and_a_direction_is_kept() {
        let ring: Vec<DVec2> = (0..200)
            .map(|k| {
                let a = TAU * k as f64 / 200.0;
                DVec2::from_angle(a) * (30.0 + 0.01 * shake(k))
            })
            .collect();
        let made = Bspline::smoothed_points(&ring, true, [None, None], 0.03).unwrap();
        assert!(made.curve.is_periodic());
        assert!(made.deviation <= 0.03);
        let half = &ring[..100];
        let up = DVec2::Y;
        let made = Bspline::smoothed_points(half, false, [Some(up), None], 0.03).unwrap();
        assert!(made.deviation <= 0.03);
        assert!(made.curve.d1(0.0).angle_to(up).abs() < 1e-9);
    }
}
