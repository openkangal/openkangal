// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interpolation with derivatives given at any of the points: the cubic
//! B-spline through an ordered list of points that leaves some of them with
//! a set first derivative and, if wanted, a set second derivative
//! (docs/design/sketch-options.md).
//!
//! Every condition adds one control point and one knot, so the curve stays
//! twice continuously differentiable everywhere. Open curves average their
//! inner knots from the parameters, each counted once per condition at it;
//! closed ones keep their knots at the parameters (the curve starts at the
//! first point) and take the extra ones a third into the segment beside the
//! point.

use super::refine::{find_span, solve};
use super::{basis_ders, Bspline, BsplineError, Vector, H};
use crate::tol;

/// The derivatives wanted at one of the points, per unit of chord length: a
/// curve of about unit speed has a first derivative of length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointDerivatives<P> {
    /// The point, by its index.
    pub point: usize,
    pub first: P,
    pub second: Option<P>,
}

/// The chord parameters of the points from 0 to 1 (a closed curve: one more,
/// the return to the first point) and the whole chord length.
fn chord_params<P: Vector>(points: &[P], closed: bool) -> Result<(Vec<f64>, f64), BsplineError> {
    let n = points.len();
    let mut u = vec![0.0];
    let mut total = 0.0;
    for k in 1..n + usize::from(closed) {
        let d = (points[k % n] - points[k - 1]).norm();
        if !d.is_finite() {
            return Err(BsplineError::NotFinite);
        }
        if d <= tol::LINEAR {
            return Err(BsplineError::CoincidentPoints { index: k % n });
        }
        total += d;
        u.push(total);
    }
    for v in &mut u {
        *v /= total;
    }
    if let Some(last) = u.last_mut() {
        *last = 1.0;
    }
    Ok((u, total))
}

impl<P: Vector> Bspline<P> {
    /// The cubic through `points` in order (closed: back to the first) with
    /// the derivatives `at` some of them. Parameters by chord length over
    /// `[0, 1]`. Errors: fewer than 2 points (3 for a closed curve),
    /// coincident neighbours, a zero first derivative, a point named twice
    /// or that is not there.
    pub fn interpolate_with(
        points: &[P],
        closed: bool,
        at: &[PointDerivatives<P>],
    ) -> Result<Self, BsplineError> {
        let n_pts = points.len();
        let needed = if closed { 3 } else { 2 };
        if n_pts < needed {
            return Err(BsplineError::TooFewFitPoints {
                found: n_pts,
                needed,
            });
        }
        if points.iter().any(|p| !p.finite()) {
            return Err(BsplineError::NotFinite);
        }
        let mut conditions = vec![None; n_pts];
        for c in at {
            let length = c.first.norm();
            let slot = conditions
                .get_mut(c.point)
                .ok_or(BsplineError::BadTangent)?;
            let fits = length.is_finite()
                && length > 0.0
                && c.second.is_none_or(|s| s.finite())
                && slot.is_none();
            if !fits {
                return Err(BsplineError::BadTangent);
            }
            *slot = Some(*c);
        }
        let (u, chord) = chord_params(points, closed)?;
        // One row per condition: parameter, derivative, value.
        let mut rows: Vec<(f64, usize, P)> = Vec::new();
        for (k, &p) in points.iter().enumerate() {
            rows.push((u[k], 0, p));
            if let Some(c) = conditions[k] {
                rows.push((u[k], 1, c.first * chord));
                if let Some(second) = c.second {
                    rows.push((u[k], 2, second * (chord * chord)));
                }
            }
        }
        let n = rows.len();
        let p = 3.min(n - 1);
        if rows.iter().any(|r| r.1 > p) {
            return Err(BsplineError::BadTangent);
        }
        let coordinates = |v: P| H { p: v, w: 0.0 }.coords();
        let rhs: Vec<[f64; 4]> = rows.iter().map(|r| coordinates(r.2)).collect();
        let back = |x: Vec<[f64; 4]>| -> Vec<P> {
            x.iter().map(|c| P::from_coords(&c[..P::DIM])).collect()
        };
        if closed {
            let mut knots = Vec::with_capacity(n + 1);
            for k in 0..n_pts {
                let here = u[k + 1] - u[k];
                knots.push(u[k]);
                if conditions[k].is_some() {
                    knots.push(u[k] + here / 3.0);
                }
                if conditions[(k + 1) % n_pts].is_some_and(|c| c.second.is_some()) {
                    knots.push(u[k] + here * 2.0 / 3.0);
                }
            }
            knots.push(1.0);
            // A periodic curve with placeholder points gives the basis; its
            // columns fold onto the distinct points.
            let probe = Bspline::periodic(p, &knots, vec![P::ZERO; n], None)?;
            let matrix = rows
                .iter()
                .map(|&(t, order, _)| {
                    let t = probe.normalize(t);
                    let span = probe.span(t);
                    let basis = probe.basis(span, t)[order];
                    let mut row = vec![0.0; n];
                    for (r, value) in basis.iter().enumerate().take(p + 1) {
                        row[(span - p + r) % n] += value;
                    }
                    row
                })
                .collect();
            return Bspline::periodic(p, &knots, back(solve(matrix, rhs)?), None);
        }
        let mut knots = vec![0.0; p + 1];
        for j in 1..n - p {
            knots.push(rows[j..j + p].iter().map(|r| r.0).sum::<f64>() / p as f64);
        }
        knots.extend(std::iter::repeat_n(1.0, p + 1));
        let matrix = rows
            .iter()
            .map(|&(t, order, _)| {
                let span = find_span(&knots, p, n, t);
                let basis = basis_ders(&knots, p, span, t)[order];
                let mut row = vec![0.0; n];
                row[span - p..=span].copy_from_slice(&basis[..=p]);
                row
            })
            .collect();
        let mut out = back(solve(matrix, rhs)?);
        // The ends are interpolated: keep them bit-exact.
        out[0] = points[0];
        out[n - 1] = points[n_pts - 1];
        Bspline::new(p, knots, out, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::BsplineCurve2;
    use glam::DVec2;

    /// A cable clip's outline: uneven spacing, a sharp turn.
    fn clip() -> Vec<DVec2> {
        [
            (0.0, 0.0),
            (12.0, 9.0),
            (31.0, 14.0),
            (36.0, 4.0),
            (58.0, -6.0),
        ]
        .map(|(x, y)| DVec2::new(x, y))
        .to_vec()
    }

    fn check(c: &BsplineCurve2, points: &[DVec2], closed: bool, at: &[PointDerivatives<DVec2>]) {
        let u = chord_params(points, closed).unwrap().0;
        for (k, p) in points.iter().enumerate() {
            assert!(c.eval(u[k]).distance(*p) < 1e-9, "point {k}");
        }
        for d in at {
            let [_, d1, d2] = c.ders(u[d.point]);
            let bend = d1.perp_dot(d2) / d1.length().powi(3);
            assert!(d1.normalize().distance(d.first.normalize()) < 1e-9);
            if let Some(second) = d.second {
                let wanted = d.first.perp_dot(second) / d.first.length().powi(3);
                assert!((bend - wanted).abs() < 1e-9, "{bend} against {wanted}");
            }
        }
    }

    #[test]
    fn derivatives_are_met_at_ends_and_inner_points_open_and_closed() {
        let points = clip();
        let at = |point, x, y, bend: Option<f64>| {
            let first = DVec2::new(x, y);
            PointDerivatives {
                point,
                first,
                second: bend.map(|k| first.perp() * k * first.length()),
            }
        };
        let cases = [
            vec![at(0, 0.0, 1.0, None)],
            vec![at(2, 1.0, 0.2, None)],
            vec![at(0, 0.4, 1.0, Some(-0.05)), at(4, 1.0, 0.0, Some(0.02))],
            vec![at(1, 1.0, 0.8, Some(0.0)), at(2, 0.8, -0.9, Some(-0.2))],
        ];
        for conditions in &cases {
            for closed in [false, true] {
                let c = Bspline::interpolate_with(&points, closed, conditions).unwrap();
                check(&c, &points, closed, conditions);
                assert_eq!(c.is_periodic(), closed);
            }
        }
    }

    #[test]
    fn two_points_and_wrong_conditions() {
        let points = [DVec2::ZERO, DVec2::new(20.0, 0.0)];
        let up = PointDerivatives {
            point: 0,
            first: DVec2::Y,
            second: None,
        };
        let c = Bspline::interpolate_with(&points, false, &[up]).unwrap();
        check(&c, &points, false, &[up]);
        let twice = Bspline::interpolate_with(&points, false, &[up, up]);
        assert_eq!(twice, Err(BsplineError::BadTangent));
        let gone = PointDerivatives { point: 2, ..up };
        assert!(Bspline::interpolate_with(&points, false, &[gone]).is_err());
    }
}
