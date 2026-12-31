// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cubic B-splines through curves given as functions
//! (docs/design/gsd-offset-extrapolate-blend.md §1).
//!
//! [`fit_curve`] interpolates at evenly spaced parameters, twice as many until
//! the spline lies within the tolerance midway between them.
//!
//! A curve moved off a free-form surface bends in a jump wherever it crosses
//! a knot line of that surface: the normal it follows is only once
//! differentiable there. Evenly spaced points come nearer to such a curve
//! only with the square of their spacing. [`fit_between`] is told where these
//! places are, fits the pieces between them and joins them without a kink.
//!
//! The parameter of a traced cut jumps in speed at every point the cut was
//! traced by. Such a curve is run through again by its length first
//! ([`fit_evenly`]), from its points and tangents.

use crate::bspline::BsplineCurve;
use crate::tol;
use glam::DVec3;

/// The fewest and the most samples.
const SAMPLES: [usize; 2] = [8, 1024];

/// A cubic B-spline curve through `at(t)` over `range`, within `tolerance`
/// of it midway between its samples, at the same parameters. `closed`: `at`
/// ends where it starts, a periodic curve. `None` when no fit gets there.
fn fit_curve(
    at: &dyn Fn(f64) -> DVec3,
    [a, b]: [f64; 2],
    closed: bool,
    tolerance: f64,
) -> Option<BsplineCurve> {
    let mut n = SAMPLES[0];
    while n <= SAMPLES[1] {
        if crate::interrupt::stopped() {
            return None;
        }
        let ts: Vec<f64> = (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect();
        let points: Vec<DVec3> = ts.iter().map(|&t| at(t)).collect();
        let through = &points[..if closed { n } else { n + 1 }];
        let curve = BsplineCurve::interpolate_at(through, &ts, 3, closed).ok()?;
        let near = |w: &[f64]| {
            let t = 0.5 * (w[0] + w[1]);
            curve.eval(t).distance(at(t)) <= tolerance
        };
        if ts.windows(2).all(near) {
            return Some(curve);
        }
        n *= 2;
    }
    None
}

/// [`fit_curve`] of a function that bends in a jump at the parameters
/// `breaks` (increasing, inside the range): the pieces between them are
/// fitted one by one and joined with one derivative on both sides.
pub(crate) fn fit_between(
    at: &dyn Fn(f64) -> DVec3,
    range: [f64; 2],
    breaks: &[f64],
    closed: bool,
    tolerance: f64,
) -> Option<BsplineCurve> {
    let [a, b] = range;
    let apart = CLOSEST_BREAKS * (b - a);
    let mut ends = vec![a];
    for &t in breaks {
        if t - ends[ends.len() - 1] > apart && b - t > apart {
            ends.push(t);
        }
    }
    if ends.len() == 1 {
        return fit_curve(at, range, closed, tolerance);
    }
    ends.push(b);
    // Half the tolerance for the fits: the joints take a little.
    let pieces = (ends.windows(2))
        .map(|w| fit_curve(at, [w[0], w[1]], false, 0.5 * tolerance))
        .collect::<Option<Vec<_>>>()?;
    joined(&pieces, closed)
}

/// Two breaks closer than this share of the range are one.
const CLOSEST_BREAKS: f64 = 1e-6;

/// Cubic pieces that end where the next one starts as one curve, once
/// differentiable at the joints. The derivative there is the mean of the two
/// sides', weighted by their knot spans: the longer the span, the better a fit
/// within a tolerance knows it, and the farther a change of it reaches.
fn joined(pieces: &[BsplineCurve], closed: bool) -> Option<BsplineCurve> {
    let n = pieces.len();
    let mut points: Vec<Vec<DVec3>> = pieces.iter().map(|c| c.points().to_vec()).collect();
    for k in 0..n {
        let next = (k + 1) % n;
        if next == 0 && !closed {
            break;
        }
        let last = points[k].len() - 1;
        let joint = points[k][last];
        let (before, after) = (pieces[k].knots(), pieces[next].knots());
        let (h0, h1) = (before[last + 1] - before[last], after[4] - after[3]);
        let slope = (pieces[k].end_tangent() * h0 + pieces[next].start_tangent() * h1) / (h0 + h1);
        points[k][last - 1] = joint - slope * (h0 / 3.0);
        points[next][0] = joint;
        points[next][1] = joint + slope * (h1 / 3.0);
    }
    // At a joint the curve passes where its neighbours say: the control point
    // there and the third knot are left out.
    let (first, last) = (pieces[0].domain()[0], pieces[n - 1].domain()[1]);
    let (mut inner_knots, mut inner_points) = (Vec::new(), Vec::new());
    for (k, piece) in pieces.iter().enumerate() {
        let count = points[k].len();
        if k > 0 {
            inner_knots.extend([piece.domain()[0]; 2]);
        }
        inner_knots.extend_from_slice(&piece.knots()[4..count]);
        inner_points.extend_from_slice(&points[k][1..count - 1]);
    }
    if closed {
        // The first control point of the period is the last but one before
        // the joint at its start.
        let mut knots = vec![first; 2];
        knots.extend(inner_knots);
        knots.push(last);
        inner_points.rotate_right(2);
        return BsplineCurve::periodic(3, &knots, inner_points, None).ok();
    }
    let mut knots = vec![first; 4];
    knots.extend(inner_knots);
    knots.extend([last; 4]);
    inner_points.insert(0, points[0][0]);
    inner_points.push(*points[n - 1].last()?);
    BsplineCurve::new(3, knots, inner_points, None).ok()
}

/// The fewest pieces of a curve run through evenly, and the most halvings of
/// one of them.
const EVEN_PIECES: usize = 8;
const HALVINGS: usize = 20;

/// A point of a curve with the unit tangent there, and its parameter.
#[derive(Clone, Copy)]
struct Place {
    t: f64,
    point: DVec3,
    tangent: DVec3,
}

/// The curve `at` (its point and its unit tangent at a parameter) over
/// `range` within `tolerance`, its parameter in step with its length: cubic
/// pieces through points of the curve along its tangents, halved until they
/// are near enough. However the speed of `at` jumps, the pieces do not.
pub(crate) fn fit_evenly(
    at: &dyn Fn(f64) -> (DVec3, DVec3),
    [a, b]: [f64; 2],
    closed: bool,
    tolerance: f64,
) -> Option<BsplineCurve> {
    let place = |t: f64| {
        let (point, tangent) = at(t);
        Place { t, point, tangent }
    };
    let ends: Vec<Place> = (0..=EVEN_PIECES)
        .map(|k| place(a + (b - a) * k as f64 / EVEN_PIECES as f64))
        .collect();
    // The pieces still to do, the next one last.
    let mut open: Vec<(Place, Place, usize)> =
        ends.windows(2).rev().map(|w| (w[0], w[1], 0)).collect();
    let mut done: Vec<([DVec3; 4], f64)> = Vec::new();
    while let Some((from, to, halvings)) = open.pop() {
        if crate::interrupt::stopped() || !(from.point.is_finite() && to.point.is_finite()) {
            return None;
        }
        let middle = place(0.5 * (from.t + to.t));
        let chord = from.point.distance(to.point);
        let halves = from.point.distance(middle.point) + middle.point.distance(to.point);
        let length = (4.0 * halves - chord) / 3.0;
        let handle = length / 3.0;
        let piece = [
            from.point,
            from.point + from.tangent * handle,
            to.point - to.tangent * handle,
            to.point,
        ];
        let near = |f: f64| {
            let g = 1.0 - f;
            let p = piece[0] * (g * g * g)
                + piece[1] * (3.0 * g * g * f)
                + piece[2] * (3.0 * g * f * f)
                + piece[3] * (f * f * f);
            // The place of the curve beside `p`.
            let mut t = from.t + (to.t - from.t) * f;
            let mut off = f64::INFINITY;
            for _ in 0..3 {
                let (q, along) = at(t);
                let ahead = (p - q).dot(along);
                off = (p - q - along * ahead).length();
                t = (t + ahead * (to.t - from.t) / length).clamp(from.t, to.t);
            }
            off <= tolerance
        };
        if length <= tol::LINEAR || [0.25, 0.5, 0.75].into_iter().all(near) {
            done.push((piece, length));
        } else if halvings < HALVINGS {
            open.push((middle, to, halvings + 1));
            open.push((from, middle, halvings + 1));
        } else {
            return None;
        }
    }
    let whole: f64 = done.iter().map(|(_, length)| length).sum();
    let count = done.len();
    let (mut run, mut start) = (0.0, a);
    let mut pieces = Vec::with_capacity(count);
    for (k, (points, length)) in done.into_iter().enumerate() {
        run += length;
        let end = if k + 1 == count {
            b
        } else {
            a + (b - a) * run / whole
        };
        let knots = [[start; 4], [end; 4]].concat();
        pieces.push(BsplineCurve::new(3, knots, points.to_vec(), None).ok()?);
        start = end;
    }
    joined(&pieces, closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An arc of radius 40 whose parameter runs at another speed over every
    /// one of nine pieces.
    fn jerky(t: f64) -> DVec3 {
        let piece = t.floor();
        let speed = [1.0, 1.4, 0.7][piece as usize % 3];
        let before: f64 = (0..piece as usize).map(|k| [1.0, 1.4, 0.7][k % 3]).sum();
        let a = 0.2 * (before + speed * (t - piece));
        DVec3::new(40.0 * a.cos(), 40.0 * a.sin(), 3.0 * a)
    }

    #[test]
    fn a_smooth_curve_that_is_run_through_in_jerks_is_fitted() {
        let tolerance = 0.1 * tol::LINEAR;
        let at = |t: f64| {
            let p = jerky(t);
            (p, DVec3::new(-p.y, p.x, 3.0).normalize())
        };
        let fit = fit_evenly(&at, [0.0, 9.0], false, tolerance).expect("a fit");
        assert_eq!(fit.domain(), [0.0, 9.0]);
        for k in 0..=500 {
            let p = fit.eval(9.0 * k as f64 / 500.0);
            let a = p.y.atan2(p.x).rem_euclid(std::f64::consts::TAU);
            let on = DVec3::new(40.0 * a.cos(), 40.0 * a.sin(), 3.0 * a);
            assert!(p.distance(on) < 2.0 * tolerance, "{k}: {p}");
        }
    }

    /// A line, then an arc of radius 2, then a line: twelve times as long as
    /// the arc, whose ends are the breaks.
    fn bent(t: f64) -> DVec3 {
        let (sin, cos) = t.clamp(0.0, 1.5).sin_cos();
        let end = 2.0 * DVec3::new(sin, 1.0 - cos, 0.0);
        let on = if t < 0.0 { t } else { (t - 1.5).max(0.0) };
        end + 2.0 * on * DVec3::new(cos, sin, 0.0)
    }

    #[test]
    fn a_curve_that_bends_in_jumps_is_fitted_between_them() {
        let range = [-9.0, 9.0];
        let tolerance = 0.1 * tol::LINEAR;
        assert!(fit_curve(&bent, range, false, tolerance).is_none());
        let fit = fit_between(&bent, range, &[0.0, 1.5], false, tolerance).expect("a fit");
        assert_eq!(fit.domain(), range);
        assert!(fit.points().len() < 200, "{}", fit.points().len());
        for k in 0..=1000 {
            let t = -9.0 + 18.0 * k as f64 / 1000.0;
            assert!(fit.eval(t).distance(bent(t)) < tolerance, "{t}");
        }
        for t in [0.0, 1.5] {
            let kink = fit.d1(t - 1e-9).distance(fit.d1(t + 1e-9));
            assert!(kink < 1e-6, "{kink}");
        }
    }

    /// A stadium: two half circles and the lines between them.
    #[test]
    fn a_closed_curve_that_bends_in_jumps_comes_back_to_its_start() {
        use std::f64::consts::PI;
        let half = |t: f64| {
            let a = t.min(PI);
            DVec3::new(a.sin(), -a.cos(), 0.0) - DVec3::X * (t - PI).max(0.0)
        };
        let length = PI + 4.0;
        let at = |t: f64| {
            let t = t.rem_euclid(2.0 * length);
            let p = half(t % length) + DVec3::X * 2.0;
            if t < length {
                p
            } else {
                -p
            }
        };
        let breaks = [PI, length, length + PI];
        let fit = fit_between(&at, [0.0, 2.0 * length], &breaks, true, 1e-7).expect("a fit");
        assert!(fit.is_periodic());
        assert_eq!(fit.domain(), [0.0, 2.0 * length]);
        for k in 0..=1000 {
            let t = 2.0 * length * k as f64 / 1000.0;
            assert!(fit.eval(t).distance(at(t)) < 1e-7, "{t}");
        }
    }

    #[test]
    fn a_smooth_function_is_fitted_at_its_own_parameters() {
        let f = |t: f64| DVec3::new(10.0 * t.cos(), 10.0 * t.sin(), t * t);
        let fit = fit_curve(&f, [0.0, 2.0], false, 1e-7).expect("a fit");
        for k in 0..=100 {
            let t = 2.0 * k as f64 / 100.0;
            assert!(fit.eval(t).distance(f(t)) < 2e-7, "{t}");
        }
    }
}
