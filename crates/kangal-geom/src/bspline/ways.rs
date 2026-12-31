// SPDX-License-Identifier: AGPL-3.0-or-later
//! A curve by its control points, and an end that takes the direction and the
//! bend of a neighbour.

use super::continuity::curvature_vector;
use super::shape::end_points;
use super::{BsplineCurve, BsplineError};
use glam::DVec3;

/// The clamped curve of `degree` (lowered to one less than the points) with
/// these control points and even knots.
pub fn control_curve(points: &[DVec3], degree: usize) -> Result<BsplineCurve, BsplineError> {
    let n = points.len();
    if n < 2 || degree == 0 {
        return Err(BsplineError::BadParameter);
    }
    let p = degree.min(n - 1);
    let spans = n - p;
    let mut knots = vec![0.0; p + 1];
    knots.extend((1..spans).map(|i| i as f64 / spans as f64));
    knots.extend(vec![1.0; p + 1]);
    BsplineCurve::new(p, knots, points.to_vec(), None)
}

/// `curve` with the unit direction `along` of its travel at an end and, if
/// given, the curvature vector `bend` there. It keeps its end point and its
/// speed. Changed are the two points next to the end; `within`: knots are put in
/// first, so that nothing past the first span moves, nor past that place.
pub fn follow_end(
    curve: &BsplineCurve,
    at_end: bool,
    along: DVec3,
    bend: Option<DVec3>,
    within: Option<f64>,
) -> Result<BsplineCurve, BsplineError> {
    let mut c = curve.to_clamped();
    if c.is_rational() {
        return Err(BsplineError::BadParameter);
    }
    c = c.elevate(3usize.saturating_sub(c.degree()))?;
    let p = c.degree();
    if let Some(place) = within {
        let breaks = c.breaks();
        let m = breaks.len();
        // A curve through few points has one span over several of them: the span
        // alone would let the points past the first one go.
        let (a, b) = if at_end {
            (breaks[m - 1], breaks[m - 2].max(place))
        } else {
            (breaks[0], breaks[1].min(place))
        };
        if !(place.is_finite() && a != b && (b < a) == at_end) {
            return Err(BsplineError::BadParameter);
        }
        for k in [0.25, 0.5, 0.75] {
            c = c.insert_knot(a + (b - a) * k, 1)?;
        }
    }
    let [a, b] = c.domain();
    let [at, d1, d2] = c.ders(if at_end { b } else { a });
    let speed = d1.length();
    let mut ders = vec![at, along * speed];
    if let Some(k) = bend {
        // What runs along the curve only says how it is run: that stays.
        let run = d2.dot(d1.normalize_or_zero());
        ders.push(k * speed * speed + along * run);
    }
    let mut points = c.points().to_vec();
    let n = points.len();
    for (i, q) in end_points(c.knots(), p, n, at_end, &ders) {
        points[i] = q;
    }
    BsplineCurve::new(p, c.knots().to_vec(), points, None)
}

/// The unit direction and the curvature vector of `curve` at `t`.
pub fn leaving(curve: &BsplineCurve, t: f64) -> (DVec3, DVec3) {
    let [_, d1, d2] = curve.ders(t);
    (d1.normalize_or_zero(), curvature_vector(d1, d2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> Vec<DVec3> {
        [
            (0.0, 0.0),
            (10.0, 15.0),
            (25.0, 12.0),
            (30.0, -5.0),
            (50.0, 0.0),
            (60.0, 9.0),
        ]
        .map(|(x, y)| DVec3::new(x, y, 0.1 * x))
        .to_vec()
    }

    #[test]
    fn a_control_curve_has_its_points_and_no_more() {
        let c = control_curve(&points(), 3).unwrap();
        assert_eq!(c.points().len(), 6);
        assert_eq!(c.breaks().len(), 4);
        assert!(c.start().distance(points()[0]) < 1e-12);
        assert!(c.end().distance(points()[5]) < 1e-12);
        // Two points are a line, whatever the degree.
        assert_eq!(control_curve(&points()[..2], 5).unwrap().degree(), 1);
    }

    #[test]
    fn an_end_takes_direction_and_bend_and_the_rest_stays() {
        let c = control_curve(&points(), 3).unwrap();
        let along = DVec3::new(1.0, 1.0, 0.0).normalize();
        let bend = DVec3::new(-1.0, 1.0, 0.0).normalize() * 0.05;
        for at_end in [false, true] {
            let far_end = if at_end { 0.0 } else { 1.0 };
            for within in [None, Some(far_end)] {
                let made = follow_end(&c, at_end, along, Some(bend), within).unwrap();
                let [a, b] = made.domain();
                let (t, k) = leaving(&made, if at_end { b } else { a });
                assert!(t.distance(along) < 1e-12, "{t}");
                assert!(k.distance(bend) < 1e-10, "{k}");
                let mid = if at_end { 0.5 } else { 0.6 };
                let far = made.eval(mid).distance(c.eval(mid));
                assert_eq!(far < 1e-12, within.is_some(), "{far}");
            }
        }
    }

    #[test]
    fn a_curve_of_one_span_moves_no_further_than_told() {
        let c = control_curve(&points()[..4], 3).unwrap();
        assert_eq!(c.breaks().len(), 2);
        let bend = DVec3::new(-1.0, 1.0, 0.0).normalize() * 0.05;
        let along = DVec3::new(1.0, 1.0, 0.0).normalize();
        for (at_end, place, still) in [(false, 0.4, [0.4, 0.7]), (true, 0.6, [0.3, 0.6])] {
            let made = follow_end(&c, at_end, along, Some(bend), Some(place)).unwrap();
            for t in still {
                let far = made.eval(t).distance(c.eval(t));
                assert!(far < 1e-12, "{far} at {t}");
            }
        }
    }
}
