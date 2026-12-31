// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves that stop short made longer up to another one: an arc runs on
//! along its circle or ellipse, a spline straight on from its end.

use super::{carrier_intersections, contains, ends, param, param_span, with_end, End};
use super::{EPS, TAU};
use crate::curve_offset::FreeCurve;
use glam::DVec2;
use kangal_kernel::profile::Curve2;

/// A curve made longer: the end that moved, where it is now, the curve.
#[derive(Clone, Debug)]
pub struct Extended {
    pub end: End,
    pub at: DVec2,
    pub curve: Curve2,
}

/// `curve` (an arc, an elliptic arc or an open spline) run on until it meets
/// the carrier of `other`; of several places the one nearest `near`. `None`
/// when it meets it nowhere beyond its ends.
pub fn extended(curve: &Curve2, other: &Curve2, near: DVec2) -> Option<Extended> {
    let nearest = |all: Vec<(End, DVec2)>| {
        all.into_iter()
            .min_by(|a, b| a.1.distance(near).total_cmp(&b.1.distance(near)))
    };
    match curve {
        Curve2::Spline { closed: false, .. } => {
            let free = FreeCurve::of(curve)?;
            let [t0, t1] = free.domain();
            let mut found = Vec::new();
            for (end, t, sign) in [(End::Start, t0, -1.0), (End::End, t1, 1.0)] {
                let (p, d) = (free.point(t), free.tangent(t) * sign);
                let ray = Curve2::Line { a: p, b: p + d };
                let meets = carrier_intersections(&ray, other);
                found.extend(
                    (meets.into_iter())
                        .filter(|q| (*q - p).dot(d) > EPS)
                        .map(|q| (end, q)),
                );
            }
            let (end, at) = nearest(found)?;
            // Beyond an end the parameter runs on at the speed it has there.
            let (from, to) = match end {
                End::Start => (t0 - at.distance(free.point(t0)) / speed(&free, t0)?, t1),
                End::End => (t0, t1 + at.distance(free.point(t1)) / speed(&free, t1)?),
            };
            let curve = free.part(from, to).ok()?;
            Some(Extended { end, at, curve })
        }
        Curve2::Arc { .. } | Curve2::Ellipse { arc: Some(_), .. } => {
            let beyond = carrier_intersections(curve, other)
                .into_iter()
                .filter(|p| !contains(curve, *p))
                .map(|p| (End::End, p))
                .collect();
            let (_, at) = nearest(beyond)?;
            // The end it lies nearer to along the carrier.
            let (u, span) = (param(curve, at).rem_euclid(TAU), param_span(curve));
            let end = if u - span <= TAU - u {
                End::End
            } else {
                End::Start
            };
            let curve = with_end(curve, end, at)?;
            Some(Extended { end, at, curve })
        }
        _ => None,
    }
}

fn speed(free: &FreeCurve, t: f64) -> Option<f64> {
    let v = free.derivative(t).length();
    (v > 1.0e-12).then_some(v)
}

/// Where the carrier of `curve` meets `other`, run on where it stops short.
pub fn meets_run_on(curve: &Curve2, other: &Curve2, near: DVec2) -> Vec<DVec2> {
    let meets = carrier_intersections(curve, other);
    if !meets.is_empty() || ends(other).is_none() {
        return meets;
    }
    match extended(other, curve, near) {
        Some(e) => vec![e.at],
        None => meets,
    }
}

/// Are the two curves the same within `tol`, where the first one runs?
#[cfg(test)]
fn follows(a: &Curve2, b: &Curve2, tol: f64) -> bool {
    (0..=40).all(|k| {
        let p = super::point_at(a, param_span(a) * f64::from(k) / 40.0);
        super::distance(b, p) <= tol
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn wall(x: f64) -> Curve2 {
        Curve2::Line {
            a: v(x, -100.0),
            b: v(x, 100.0),
        }
    }

    #[test]
    fn a_spline_runs_straight_on_to_a_wall() {
        let s = Curve2::Spline {
            points: vec![v(0.0, 0.0), v(10.0, 8.0), v(25.0, 5.0)],
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        let made = extended(&s, &wall(40.0), v(25.0, 5.0)).unwrap();
        assert_eq!(made.end, End::End);
        let (a, b) = ends(&made.curve).unwrap();
        assert!(a.distance(v(0.0, 0.0)) < 1e-9 && b.distance(made.at) < 1e-9);
        assert!((b.x - 40.0).abs() < 1e-9);
        assert!(follows(&s, &made.curve, 2.0e-3));
        // The other way: the start moves.
        let back = extended(&s, &wall(-10.0), v(0.0, 0.0)).unwrap();
        assert_eq!(back.end, End::Start);
        assert!((ends(&back.curve).unwrap().0.x + 10.0).abs() < 1e-9);
        // The wall is reached by its end, seen from the wall too.
        assert_eq!(meets_run_on(&wall(40.0), &s, v(40.0, 0.0)).len(), 1);
    }

    #[test]
    fn an_arc_runs_on_along_its_circle() {
        let quarter = Curve2::Arc {
            center: v(0.0, 0.0),
            start: v(10.0, 0.0),
            end: v(0.0, 10.0),
        };
        let made = extended(&quarter, &wall(-6.0), v(-6.0, 8.0)).unwrap();
        assert_eq!(made.end, End::End);
        assert!(made.at.distance(v(-6.0, 8.0)) < 1e-9);
        let down = extended(&quarter, &wall(8.0), v(8.0, -6.0)).unwrap();
        assert_eq!(down.end, End::Start);
        assert!(down.at.distance(v(8.0, -6.0)) < 1e-9);
        assert!((param_span(&down.curve) - (TAU / 4.0 + 0.6_f64.asin())).abs() < 1e-9);
    }
}
