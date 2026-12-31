// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shortest way between two points of a surface
//! (docs/design/surface-options.md §24): a row of places on it, each pulled
//! straight by its two neighbours except square to the surface, solved by
//! Newton with shortened steps.

use super::GsdWireError;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::wireframe::Piece;
use glam::{DMat2, DVec2, DVec3};
use std::sync::Arc;

/// Pieces to start with, and the most.
const FIRST: usize = 16;
const MOST: usize = 1024;
/// Newton rounds, and halvings of one step.
const ROUNDS: usize = 40;
const HALVINGS: usize = 10;
/// The length has settled, and the curve lies on the surface, within this (mm).
const LENGTH: f64 = 1e-4;
const OFF: f64 = 1e-3;

fn chord(points: &[DVec3]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// What pulls each inner place along the surface.
fn pull(s: &Surface, way: &[DVec2]) -> Vec<DVec2> {
    let p: Vec<DVec3> = way.iter().map(|x| s.eval(*x)).collect();
    (1..way.len() - 1)
        .map(|i| {
            let d = p[i + 1] - 2.0 * p[i] + p[i - 1];
            let [u, v] = s.d1(way[i]);
            DVec2::new(d.dot(u), d.dot(v))
        })
        .collect()
}

/// The way pulled straight; `None` when it does not settle, or when nothing
/// holds it (two points opposite each other on a ball).
fn straightened(s: &Surface, mut way: Vec<DVec2>, size: f64) -> Option<Vec<DVec2>> {
    let sum = |f: &[DVec2]| f.iter().map(|x| x.length_squared()).sum::<f64>();
    let mut force = pull(s, &way);
    for _ in 0..ROUNDS {
        let slopes: Vec<[DVec3; 2]> = way.iter().map(|x| s.d1(*x)).collect();
        let p: Vec<DVec3> = way.iter().map(|x| s.eval(*x)).collect();
        // Row a, column b: S_a here times S_b there.
        let times = |i: usize, j: usize| {
            let ([u, v], [x, y]) = (slopes[i], slopes[j]);
            DMat2::from_cols(
                DVec2::new(u.dot(x), v.dot(x)),
                DVec2::new(u.dot(y), v.dot(y)),
            )
        };
        let n = way.len();
        let mut after = vec![DMat2::ZERO; n];
        let mut right = vec![DVec2::ZERO; n];
        for i in 1..n - 1 {
            let d = p[i + 1] - 2.0 * p[i] + p[i - 1];
            let [uu, uv, vv] = s.d2(way[i]);
            let bent = DMat2::from_cols(
                DVec2::new(d.dot(uu), d.dot(uv)),
                DVec2::new(d.dot(uv), d.dot(vv)),
            );
            let own = times(i, i) * -2.0 + bent - times(i, i - 1) * after[i - 1];
            let scale = times(i, i).determinant();
            if !(own.determinant().abs() > 1e-9 * scale && scale > 0.0) {
                return None;
            }
            let inverse = own.inverse();
            after[i] = inverse * times(i, i + 1);
            right[i] = inverse * (-force[i - 1] - times(i, i - 1) * right[i - 1]);
        }
        let mut step = vec![DVec2::ZERO; n];
        for i in (1..n - 1).rev() {
            step[i] = right[i] - after[i] * step[i + 1];
        }
        let now = sum(&force);
        let mut part = 1.0;
        let mut moved = None;
        for _ in 0..=HALVINGS {
            let tried: Vec<DVec2> = (way.iter().zip(&step))
                .map(|(x, d)| *x + *d * part)
                .collect();
            let f = pull(s, &tried);
            if f.iter().all(|x| x.is_finite()) && (sum(&f) < now || now == 0.0) {
                moved = Some((tried, f));
                break;
            }
            part *= 0.5;
        }
        let far = (step.iter().zip(&slopes))
            .map(|(d, [u, v])| (*u * d.x + *v * d.y).length())
            .fold(0.0, f64::max);
        // Rounding may leave no better place to go to.
        if far <= 1e-9 * size || (moved.is_none() && far <= 1e-6 * size) {
            return Some(moved.map_or(way, |m| m.0));
        }
        (way, force) = moved?;
    }
    None
}

/// Twice as many places.
fn doubled(way: &[DVec2]) -> Vec<DVec2> {
    let mut out = vec![way[0]];
    for w in way.windows(2) {
        out.extend([0.5 * (w[0] + w[1]), w[1]]);
    }
    out
}

/// The way from one start in the parameters, and its length.
fn settled(s: &Surface, a: DVec2, b: DVec2) -> Option<(Vec<DVec2>, f64)> {
    let size = s.eval(a).distance(s.eval(b)).max(1e-6);
    let straight =
        |n: usize| -> Vec<DVec2> { (0..=n).map(|k| a.lerp(b, k as f64 / n as f64)).collect() };
    let long = |way: &[DVec2]| chord(&way.iter().map(|x| s.eval(*x)).collect::<Vec<_>>());
    let mut way = straightened(s, straight(FIRST), size)?;
    let mut last = (long(&way), f64::INFINITY);
    while way.len() <= MOST {
        let finer = straightened(s, doubled(&way), size)?;
        let sum = long(&finer);
        // The chords are short by a share that falls with the square.
        let whole = (4.0 * sum - last.0) / 3.0;
        let held = (whole - last.1).abs() < LENGTH;
        way = finer;
        last = (sum, whole);
        if held {
            return Some((way, whole));
        }
    }
    None
}

/// The shortest way from `a` to `b` over `surface`, without its borders, and its
/// length. On a surface that closes both ways round are tried.
pub fn shortest(surface: &Surface, a: DVec3, b: DVec3) -> Result<(Piece, f64), GsdWireError> {
    let (from, to) = (surface.project(a), surface.project(b));
    if surface.eval(from).distance(a) > OFF || surface.eval(to).distance(b) > OFF {
        return Err(GsdWireError::BadValue("off_support"));
    }
    let domain = surface.domain();
    let ways = |period: Option<f64>| match period {
        Some(p) => vec![0.0, p, -p],
        None => vec![0.0],
    };
    let mut best: Option<(Vec<DVec2>, f64)> = None;
    for u in ways(domain.u_period) {
        for v in ways(domain.v_period) {
            let found = settled(surface, from, to + DVec2::new(u, v));
            if let Some(found) = found.filter(|f| best.as_ref().is_none_or(|b| f.1 < b.1)) {
                best = Some(found);
            }
        }
    }
    let (mut way, length) = best.ok_or(GsdWireError::NoResult)?;
    loop {
        let points: Vec<DVec3> = way.iter().map(|x| surface.eval(*x)).collect();
        let n = way.len();
        let along = |i: usize, j: usize| {
            let [u, v] = surface.d1(way[i]);
            let normal = u.cross(v).normalize_or_zero();
            let d = (points[j] - points[i]) * if j > i { 1.0 } else { -1.0 };
            d - normal * d.dot(normal)
        };
        let options = Interpolation {
            start_tangent: Some(along(0, 1)),
            end_tangent: Some(along(n - 1, n - 2)),
            ..Interpolation::default()
        };
        let made = BsplineCurve::interpolate(&points, &options)
            .map_err(|e| GsdWireError::Fit(e.to_string()))?;
        let range = made.domain();
        let curve = Curve::Bspline(Arc::new(made));
        let off = (0..=2 * n)
            .map(|k| range[0] + (range[1] - range[0]) * k as f64 / (2 * n) as f64)
            .map(|t| curve.eval(t))
            .map(|p| surface.eval(surface.project(p)).distance(p))
            .fold(0.0, f64::max);
        if off <= OFF {
            return Ok(((curve, range), length));
        }
        if n > MOST {
            return Err(GsdWireError::Fit(format!("{off:.2e} mm off the surface")));
        }
        let size = a.distance(b).max(1e-6);
        way = straightened(surface, doubled(&way), size).ok_or(GsdWireError::NoResult)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::surface::{Cylinder, Sphere};
    use std::f64::consts::PI;

    const FRAME: Frame = Frame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    };

    #[test]
    fn a_way_over_a_cylinder_is_straight_when_it_is_unrolled() {
        let s = Surface::Cylinder(Cylinder {
            frame: FRAME,
            radius: 20.0,
        });
        let start = DVec3::X * 20.0;
        let (way, length) = shortest(&s, start, DVec3::new(0.0, 20.0, 30.0)).unwrap();
        let want = (10.0 * PI).hypot(30.0);
        assert!((length - want).abs() < 1e-3, "{length} for {want}");
        let (curve, [a, b]) = &way;
        for k in 0..=40 {
            let p = curve.eval(a + (b - a) * f64::from(k) / 40.0);
            let turn = p.y.atan2(p.x);
            assert!((p.z - 30.0 * turn / (0.5 * PI)).abs() < 1e-2);
        }
        // Past half way round the other side is shorter.
        let far = 1.5 * PI;
        let end = DVec3::new(20.0 * far.cos(), 20.0 * far.sin(), 30.0);
        let (_, other) = shortest(&s, start, end).unwrap();
        assert!((other - want).abs() < 1e-3, "{other}");
    }

    #[test]
    fn a_way_over_a_ball_is_a_great_circle() {
        let s = Surface::Sphere(Sphere {
            frame: FRAME,
            radius: 20.0,
        });
        let h = 20.0 * std::f64::consts::FRAC_1_SQRT_2;
        let (a, b) = (DVec3::new(h, 0.0, h), DVec3::new(0.0, h, h));
        let (way, length) = shortest(&s, a, b).unwrap();
        assert!((length - 20.0 * PI / 3.0).abs() < 1e-3, "{length}");
        let n = a.cross(b).normalize();
        let (curve, [t0, t1]) = &way;
        for k in 0..=20 {
            let p = curve.eval(t0 + (t1 - t0) * f64::from(k) / 20.0);
            assert!(p.dot(n).abs() < 2e-3);
        }
        assert!(shortest(&s, a, DVec3::X * 50.0).is_err());
    }
}
