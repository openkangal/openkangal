// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conics and B-splines of a file as the curves a sketch has.

use glam::DVec2;
use kangal_kernel::bspline::BsplineCurve2;
use kangal_kernel::profile::Curve2;
use kangal_kernel::spline_shape::{SplineForm, SplineShape, MAX_CONTROL_DEGREE, WEIGHTS};
use std::f64::consts::TAU;

/// How far a spline whose knots a sketch cannot hold may lie from the one of
/// the file, as a share of its size.
const CLOSE: f64 = 1.0e-5;

/// The curve `centre + p cos t + q sin t` from `start` over `sweep`: a
/// circle, an arc, an ellipse or a piece of one; a line when it is flat.
pub fn conic_piece(centre: DVec2, p: DVec2, q: DVec2, start: f64, sweep: f64) -> Option<Curve2> {
    let sound = [centre, p, q].iter().all(|v| v.is_finite()) && start.is_finite();
    if !sound || !sweep.is_finite() || sweep == 0.0 {
        return None;
    }
    let at = |t: f64| centre + p * t.cos() + q * t.sin();
    let whole = sweep.abs() >= TAU - 1.0e-9;
    let size = p.length().max(q.length());
    if p.perp_dot(q).abs() <= 1.0e-9 * size * size {
        // Flat: the line between its farthest points.
        let along = if p.length() >= q.length() { p } else { q };
        let way = along.try_normalize()?;
        let n = 256;
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for k in 0..=n {
            let x = (at(start + sweep * k as f64 / n as f64) - centre).dot(way);
            (lo, hi) = (lo.min(x), hi.max(x));
        }
        return Some(Curve2::Line {
            a: centre + way * lo,
            b: centre + way * hi,
        });
    }
    // Counter-clockwise from the first end to the second.
    let (mut a, mut b) = (at(start), at(start + sweep));
    if (p.perp_dot(q) > 0.0) != (sweep > 0.0) {
        (a, b) = (b, a);
    }
    let round =
        (p.length() - q.length()).abs() <= 1.0e-9 * size && p.dot(q).abs() <= 1.0e-9 * size * size;
    Some(match (round, whole) {
        (true, true) => Curve2::Circle {
            center: centre,
            radius: p.length(),
        },
        (true, false) => Curve2::Arc {
            center: centre,
            start: a,
            end: b,
        },
        _ => {
            // The axes of the ellipse, from two conjugate radii.
            let t = 0.5 * (2.0 * p.dot(q)).atan2(p.length_squared() - q.length_squared());
            let (major, minor) = (p * t.cos() + q * t.sin(), q * t.cos() - p * t.sin());
            Curve2::Ellipse {
                center: centre,
                major,
                minor: minor.length(),
                arc: (!whole).then_some([a, b]),
            }
        }
    })
}

/// A B-spline as a spline of a sketch: by its control points when the sketch
/// can hold them as they are, else through enough points of it.
pub fn sketch_spline(curve: &BsplineCurve2) -> Option<Curve2> {
    let points = curve.points();
    let line = |points: &[DVec2]| {
        let (a, b) = (*points.first()?, *points.last()?);
        let way = (b - a).try_normalize()?;
        let off = |p: &DVec2| (*p - a).perp_dot(way).abs() > 1.0e-9 * a.distance(b);
        let mut along = points.iter().map(|p| (*p - a).dot(way));
        let first = along.next()?;
        let rising = along
            .try_fold(first, |x, y| (y >= x).then_some(y))
            .is_some();
        (rising && !points.iter().any(off)).then_some(Curve2::Line { a, b })
    };
    if let Some(l) = line(points) {
        return Some(l);
    }
    held(curve).or_else(|| through(curve))
}

/// The same control points, when the sketch's own knots are those of `curve`.
fn held(curve: &BsplineCurve2) -> Option<Curve2> {
    let (points, degree) = (curve.points(), curve.degree());
    if curve.is_periodic() || degree > MAX_CONTROL_DEGREE as usize || points.len() <= degree {
        return None;
    }
    let weights = match curve.weights() {
        None => Vec::new(),
        Some(w) => {
            let one = w[0];
            let w: Vec<f64> = w.iter().map(|x| x / one).collect();
            if w.iter().any(|x| !(WEIGHTS[0]..=WEIGHTS[1]).contains(x)) {
                return None;
            }
            w
        }
    };
    let [a, b] = curve.domain();
    let spans = points.len() - degree;
    let even = curve.knots().iter().enumerate().all(|(i, k)| {
        let step = i.saturating_sub(degree).min(spans) as f64 / spans as f64;
        ((k - a) / (b - a) - step).abs() < 1.0e-9
    });
    even.then(|| Curve2::Spline {
        points: points.to_vec(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: SplineShape {
            form: SplineForm::Control {
                degree: degree as u32,
            },
            weights,
            ..SplineShape::default()
        },
    })
}

/// A spline through points of `curve`, more of them until it lies on it.
fn through(curve: &BsplineCurve2) -> Option<Curve2> {
    let breaks = curve.breaks();
    let spans: Vec<[f64; 2]> = (breaks.windows(2).map(|w| [w[0], w[1]]))
        .filter(|w| w[1] > w[0])
        .collect();
    let size = {
        let p = curve.points();
        let lo = p.iter().fold(DVec2::INFINITY, |m, q| m.min(*q));
        let hi = p.iter().fold(DVec2::NEG_INFINITY, |m, q| m.max(*q));
        lo.distance(hi)
    };
    // One that comes back to its start in the way it left it is closed.
    let (t0, t1) = (curve.start_tangent(), curve.end_tangent());
    let round = curve.start().distance(curve.end()) <= 1.0e-9 * size
        && t0.normalize_or_zero().dot(t1.normalize_or_zero()) > 1.0 - 1.0e-9;
    let mut best = None;
    // Uneven knots cost the most: across one, points an uneven way apart meet. A span of a
    // fifth beside one of four fifths needs 32 or 64 of them.
    for parts in [2, 4, 8, 16, 32, 64] {
        if best.is_some() && spans.len() * parts > 400 {
            break;
        }
        let mut points = vec![curve.start()];
        for [a, b] in &spans {
            points.extend((1..=parts).map(|k| curve.eval(a + (b - a) * k as f64 / parts as f64)));
        }
        points.dedup_by(|p, q| p.distance(*q) <= 1.0e-9 * size);
        if points.len() < 2 {
            return None;
        }
        let closed = round && points.len() > 3;
        if closed {
            points.pop();
        }
        let made = Curve2::Spline {
            points,
            closed,
            start_tangent: (!closed).then_some(t0),
            end_tangent: (!closed).then_some(t1),
            shape: SplineShape::default(),
        };
        let Some(drawn) = made.spline_curve() else {
            continue;
        };
        let checks = spans.len() * parts * 3;
        let [a, b] = curve.domain();
        let near = (0..=checks).all(|k| {
            let p = curve.eval(a + (b - a) * k as f64 / checks as f64);
            drawn.closest(p).1.distance(p) <= CLOSE * size
        });
        best = Some(made);
        if near {
            break;
        }
    }
    best
}
