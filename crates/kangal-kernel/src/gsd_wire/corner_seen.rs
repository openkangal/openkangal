// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corner of two curves that share no plane
//! (docs/design/surface-options.md §24): seen along a direction it is the arc of
//! [`corner`](super::corner), and its height goes over from the one curve to the
//! other with the slopes of both.

use super::corner::{along, ordered, places, plane_square_to, up_to, Corner};
use super::{fitted, unit, GsdWireError};
use crate::bspline::BsplineCurve;
use crate::curve::{Curve, Line};
use crate::geom::Plane;
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;
use std::sync::Arc;

/// Places the bend of the corner is read at.
const READ: usize = 256;

/// Lines as they are, other curves as B-splines over the parameters they have.
fn splines(pieces: &[Piece]) -> Result<Vec<Piece>, GsdWireError> {
    ordered(pieces)?
        .into_iter()
        .map(|p| {
            if matches!(p.0, Curve::Line(_)) {
                return Ok(p);
            }
            let c =
                crate::gsd_surface::to_bspline(&p).map_err(|e| GsdWireError::Fit(e.to_string()))?;
            let range = c.domain();
            Ok((Curve::Bspline(Arc::new(c)), range))
        })
        .collect()
}

/// The curves seen along `d`, laid into the plane through the origin, and how
/// many times faster the parameter of each runs there: 1 but for a line, whose
/// parameter is its length.
fn seen(pieces: &[Piece], d: DVec3) -> Result<(Vec<Piece>, Vec<f64>), GsdWireError> {
    let flat = |p: DVec3| p - d * p.dot(d);
    let mut out = (Vec::new(), Vec::new());
    for (c, [a, b]) in pieces {
        let (curve, range, rate) = match c {
            Curve::Line(l) => {
                let rate = flat(l.dir).length();
                if rate * (b - a) <= tol::LINEAR {
                    return Err(GsdWireError::Parallel);
                }
                let line = Line {
                    origin: flat(l.origin),
                    dir: flat(l.dir) / rate,
                };
                (Curve::Line(line), [a * rate, b * rate], rate)
            }
            Curve::Bspline(c) => {
                let points: Vec<DVec3> = c.points().iter().map(|p| flat(*p)).collect();
                let size = points.iter().map(|p| p.distance(points[0]));
                if size.fold(0.0, f64::max) <= tol::LINEAR {
                    return Err(GsdWireError::Parallel);
                }
                let made = BsplineCurve::new(
                    c.degree(),
                    c.knots().to_vec(),
                    points,
                    c.weights().map(<[f64]>::to_vec),
                )
                .map_err(|e| GsdWireError::Fit(e.to_string()))?;
                (Curve::Bspline(Arc::new(made)), [*a, *b], 1.0)
            }
            _ => return Err(GsdWireError::NoResult),
        };
        out.0.push((curve, range));
        out.1.push(rate);
    }
    Ok(out)
}

/// A corner in space and the least radius it has.
#[derive(Clone, Debug)]
pub struct SeenCorner {
    pub corner: Corner,
    pub least: f64,
}

/// The corners of `radius` between the curves `a` and `b` as they are seen along
/// `direction`, in the order of [`corners`](super::corner::corners).
pub fn corners_seen(
    a: &[Piece],
    b: &[Piece],
    radius: f64,
    direction: DVec3,
) -> Result<Vec<SeenCorner>, GsdWireError> {
    let d = unit(direction, "direction")?;
    let (a, b) = (splines(a)?, splines(b)?);
    let ((fa, ra), (fb, rb)) = (seen(&a, d)?, seen(&b, d)?);
    let plane = plane_square_to(d);
    let found = places(&fa, &fb, radius, &plane)?;
    found
        .into_iter()
        .map(|at| {
            let (i, j) = (at.first.0, at.second.0);
            let (s, t) = (at.first.1 / ra[i], at.second.1 / rb[j]);
            let ways = [along(&at.arc, 0), along(&at.arc, 1)];
            // Height, and its slope by the length of the seen curve.
            let end = |c: &Curve, t: f64, way: DVec3| {
                let v = c.d1(t);
                let run = (v - d * v.dot(d)).dot(way);
                (c.eval(t).dot(d), v.dot(d) / run)
            };
            let (h0, m0) = end(&a[i].0, s, ways[0]);
            let (h1, m1) = end(&b[j].0, t, ways[1]);
            let (arc, least) = raised(&at.arc, &plane, d, [h0, m0, h1, m1])?;
            let first = up_to(&a, i, s, ways[0]);
            let second = up_to(&b, j, t, -ways[1])
                .iter()
                .rev()
                .map(|(c, r)| c.reversed_over(*r))
                .collect();
            Ok(SeenCorner {
                corner: Corner { arc, first, second },
                least,
            })
        })
        .collect()
}

/// The flat `arc` with a height along `d` that starts at `h0` with the slope
/// `m0` and ends at `h1` with `m1`, and the least radius of the curve.
fn raised(
    arc: &Piece,
    plane: &Plane,
    d: DVec3,
    [h0, m0, h1, m1]: [f64; 4],
) -> Result<(Piece, f64), GsdWireError> {
    let (Curve::Circle(c), [a, b]) = arc else {
        return Err(GsdWireError::NoResult);
    };
    let turn = b - a;
    let long = c.radius * turn;
    // The picture lies in the plane through the origin.
    let base = plane.origin.dot(d);
    let height = |x: f64| {
        let y = 1.0 - x;
        h0 * (1.0 + 2.0 * x) * y * y + long * m0 * x * y * y + h1 * (3.0 - 2.0 * x) * x * x
            - long * m1 * y * x * x
            - base
    };
    let up = |x: f64| {
        6.0 * x * (1.0 - x) * (h1 - h0)
            + long * m0 * (1.0 - x) * (1.0 - 3.0 * x)
            + long * m1 * x * (3.0 * x - 2.0)
    };
    let bent = |x: f64| {
        6.0 * (1.0 - 2.0 * x) * (h1 - h0)
            + long * m0 * (6.0 * x - 4.0)
            + long * m1 * (6.0 * x - 2.0)
    };
    let circle = Curve::Circle(*c);
    let first = |x: f64| circle.d1(a + turn * x) * turn + d * up(x);
    let least = (0..=READ)
        .map(|k| k as f64 / READ as f64)
        .map(|x| {
            let v = first(x);
            let w = circle.d2(a + turn * x) * turn * turn + d * bent(x);
            v.length().powi(3) / v.cross(w).length().max(1e-300)
        })
        .fold(f64::INFINITY, f64::min);
    let made = fitted(
        &|x| Some(circle.eval(a + turn * x) + d * height(x)),
        [Some(first(0.0)), Some(first(1.0))],
    )?;
    Ok((made, least))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wireframe::length;

    fn line(a: DVec3, b: DVec3) -> Piece {
        (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
    }

    #[test]
    fn two_rods_past_each_other_are_joined_and_the_true_radius_told() {
        let a = line(DVec3::X * -50.0, DVec3::ZERO);
        let b = line(DVec3::Z * 10.0, DVec3::new(0.0, 50.0, 10.0));
        let made = &corners_seen(&[a], &[b], 10.0, DVec3::Z).unwrap()[0];
        assert!((made.least - 3.803297).abs() < 1e-4, "{}", made.least);
        let (c, [t0, t1]) = &made.corner.arc;
        assert!((length(c, *t0, *t1) - 19.036379).abs() < 1e-3);
        let run: Vec<Piece> = (made.corner.first.iter().cloned())
            .chain([made.corner.arc.clone()])
            .chain(made.corner.second.iter().cloned())
            .collect();
        assert_eq!(run.len(), 3);
        for w in run.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            assert!(a.0.eval(a.1[1]).distance(b.0.eval(b.1[0])) < 1e-6);
            let ways = [a.0.d1(a.1[1]), b.0.d1(b.1[0])].map(|v| v.normalize());
            assert!(ways[0].dot(ways[1]) > 1.0 - 1e-8, "{ways:?}");
        }
        // Seen along one of them there is no corner.
        let a = line(DVec3::X * -50.0, DVec3::ZERO);
        let b = line(DVec3::Z * 10.0, DVec3::new(0.0, 50.0, 10.0));
        assert!(corners_seen(&[a], &[b], 10.0, DVec3::X).is_err());
    }
}
