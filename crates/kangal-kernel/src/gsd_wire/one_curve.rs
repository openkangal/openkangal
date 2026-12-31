// SPDX-License-Identifier: AGPL-3.0-or-later
//! A run of curves as one light curve (docs/design/curve-smooth.md): the line or
//! the circle they lie on, else one B-spline run by its length with as few
//! control points as the deviation allows. Corners stay.

use super::corner::ordered;
use super::GsdWireError;
use crate::bspline::{join_chain, lighter_curve, BsplineCurve, Interpolation};
use crate::curve::{Circle, Curve, Line};
use crate::tol;
use crate::wireframe::{at_length, length, Piece};
use glam::DVec3;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// Curves this near a line or a circle are one, mm.
const EXACT: f64 = 1e-3;
/// A joint that turns by less is no corner, radians.
const CORNER: f64 = 0.5 * PI / 180.0;
/// Places a piece is read at.
const READ: usize = 32;
/// The curve all points are taken from: intervals to start with, and the most.
const FIRST: usize = 64;
const MOST: usize = 2048;

/// The one curve.
#[derive(Clone, Debug)]
pub struct OneCurve {
    pub piece: Piece,
    /// It has not left the run by more, mm.
    pub off: f64,
    /// Control points before and after.
    pub points: [usize; 2],
    /// Where the pieces met.
    pub joints: Vec<DVec3>,
}

/// The line or the circle the places lie on, run as they are.
fn known(places: &[DVec3], limit: f64) -> Option<(Piece, f64)> {
    let (a, b) = (places[0], *places.last()?);
    let long = a.distance(b);
    if long > 10.0 * tol::LINEAR {
        let way = (b - a) / long;
        let off = |p: &DVec3| ((*p - a) - way * (*p - a).dot(way)).length();
        let far = places.iter().map(off).fold(0.0, f64::max);
        if far <= limit {
            return Some(((Curve::Line(Line::through(a, b)), [0.0, long]), far));
        }
    }
    let n = places.len();
    let (p, q) = (places[n / 3] - a, places[2 * n / 3] - a);
    let normal = p.cross(q);
    let size = normal.length_squared();
    if size <= 1e-12 * p.length_squared() * q.length_squared() {
        return None;
    }
    let to = (normal.cross(p) * q.length_squared() + q.cross(normal) * p.length_squared())
        / (2.0 * size);
    let (center, radius) = (a + to, to.length());
    let z = normal.normalize();
    let far = (places.iter())
        .map(|p| {
            let d = *p - center;
            let up = d.dot(z);
            up.hypot((d - z * up).length() - radius)
        })
        .fold(0.0, f64::max);
    if far > limit {
        return None;
    }
    let x = -to / radius;
    // The turn, place by place: it may go once round.
    let turn: f64 = (places.windows(2))
        .map(|w| {
            let (d, e) = (w[0] - center, w[1] - center);
            d.cross(e).dot(z).atan2(d.dot(e))
        })
        .sum();
    if turn.abs() > TAU + 1e-6 {
        return None;
    }
    let circle = Circle {
        center,
        x,
        y: z.cross(x) * turn.signum(),
        radius,
    };
    Some(((Curve::Circle(circle), [0.0, turn.abs().min(TAU)]), far))
}

/// A stretch without a corner as one curve run by its length.
fn stretch(run: &[Piece], deviation: f64) -> Result<(BsplineCurve, f64), GsdWireError> {
    let longs: Vec<f64> = run.iter().map(|(c, r)| length(c, r[0], r[1])).collect();
    let whole: f64 = longs.iter().sum();
    let at = |s: f64| -> DVec3 {
        let mut left = s;
        for ((c, r), long) in run.iter().zip(&longs) {
            if left <= *long {
                return c.eval(at_length(c, r[0], r[1], left));
            }
            left -= long;
        }
        let (c, r) = &run[run.len() - 1];
        c.eval(r[1])
    };
    let end = |(c, r): &Piece, k: usize| c.d1(r[k]).normalize_or_zero();
    let mut n = FIRST;
    loop {
        let step = whole / n as f64;
        let points: Vec<DVec3> = (0..=n).map(|k| at(step * k as f64)).collect();
        let options = Interpolation {
            start_tangent: Some(end(&run[0], 0)),
            end_tangent: Some(end(&run[run.len() - 1], 1)),
            ..Interpolation::default()
        };
        let fine = BsplineCurve::interpolate(&points, &options)
            .map_err(|e| GsdWireError::Fit(e.to_string()))?;
        let off = (0..n)
            .map(|k| at(step * (k as f64 + 0.5)))
            .map(|p| fine.closest(p).1.distance(p))
            .fold(0.0, f64::max);
        if off <= 0.1 * deviation || n >= MOST {
            if off > 0.5 * deviation {
                return Err(GsdWireError::Fit(format!("{off:.2e} mm")));
            }
            let (light, moved) = lighter_curve(&fine, deviation - 2.0 * off)
                .map_err(|e| GsdWireError::Fit(e.to_string()))?;
            return Ok((light, moved + off));
        }
        n *= 2;
    }
}

fn points_of((c, _): &Piece) -> usize {
    match c {
        Curve::Line(_) => 2,
        Curve::Bspline(b) => b.points().len(),
        _ => 3,
    }
}

/// `pieces` as one curve within `deviation` (mm); [`GsdWireError::NoResult`] for
/// a single piece that gets no lighter.
pub fn one_curve(pieces: &[Piece], deviation: f64) -> Result<OneCurve, GsdWireError> {
    if !(deviation.is_finite() && deviation > tol::LINEAR) {
        return Err(GsdWireError::BadValue("deviation"));
    }
    let run = ordered(pieces)?;
    let before: usize = run.iter().map(points_of).sum();
    let joints: Vec<DVec3> = run[1..].iter().map(|(c, r)| c.eval(r[0])).collect();
    let mut places: Vec<DVec3> = Vec::new();
    for (c, [a, b]) in &run {
        places.extend((0..READ).map(|k| c.eval(a + (b - a) * k as f64 / READ as f64)));
    }
    let (c, r) = &run[run.len() - 1];
    places.push(c.eval(r[1]));
    if let Some((piece, off)) = known(&places, deviation.min(EXACT)) {
        let after = points_of(&piece);
        if run.len() == 1 && after >= before {
            return Err(GsdWireError::NoResult);
        }
        return Ok(OneCurve {
            piece,
            off,
            points: [before, after],
            joints,
        });
    }
    // Cut at the corners; each stretch gets light by itself.
    let mut stretches: Vec<Vec<Piece>> = vec![vec![run[0].clone()]];
    for w in run.windows(2) {
        let (a, b) = (w[0].0.d1(w[0].1[1]), w[1].0.d1(w[1].1[0]));
        if a.angle_between(b) > CORNER {
            stretches.push(Vec::new());
        }
        if let Some(last) = stretches.last_mut() {
            last.push(w[1].clone());
        }
    }
    let mut made = Vec::new();
    let mut breaks = vec![0.0];
    let mut off = 0.0f64;
    for s in &stretches {
        let (c, far) = stretch(s, deviation)?;
        off = off.max(far);
        breaks.push(breaks[breaks.len() - 1] + c.length());
        made.push(c);
    }
    let one = if made.len() == 1 {
        made.swap_remove(0)
    } else {
        join_chain(&made, &breaks, 1e-6).map_err(|e| GsdWireError::Fit(e.to_string()))?
    };
    let after = one.points().len();
    if run.len() == 1 && after >= before {
        return Err(GsdWireError::NoResult);
    }
    let range = one.domain();
    Ok(OneCurve {
        piece: (Curve::Bspline(Arc::new(one)), range),
        off,
        points: [before, after],
        joints,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spline(c: BsplineCurve) -> Piece {
        let range = c.domain();
        (Curve::Bspline(Arc::new(c)), range)
    }

    /// `at` in ten cubic pieces.
    fn pieces(at: &dyn Fn(f64) -> DVec3) -> Vec<Piece> {
        (0..10)
            .map(|k| {
                let p: Vec<DVec3> = (0..=12)
                    .map(|j| at((f64::from(k) + f64::from(j) / 12.0) / 10.0))
                    .collect();
                spline(BsplineCurve::interpolate(&p, &Interpolation::default()).unwrap())
            })
            .collect()
    }

    #[test]
    fn pieces_of_a_circle_become_the_circle() {
        let at = |x: f64| {
            let a = TAU * x;
            DVec3::new(50.0 * a.cos(), 50.0 * a.sin(), 3.0)
        };
        let made = one_curve(&pieces(&at), 0.01).unwrap();
        let (Curve::Circle(c), [a, b]) = &made.piece else {
            panic!("a circle: {:?}", made.piece)
        };
        assert!((c.radius - 50.0).abs() < 1e-3 && c.center.distance(DVec3::Z * 3.0) < 1e-3);
        assert!((b - a - TAU).abs() < 1e-6);
        assert_eq!(made.joints.len(), 9);
    }

    #[test]
    fn pieces_of_a_wave_become_one_light_curve() {
        let at = |x: f64| DVec3::new(100.0 * x, 8.0 * (TAU * x).sin(), 20.0 * x * x);
        let run = pieces(&at);
        let made = one_curve(&run, 0.02).unwrap();
        assert!(made.off <= 0.02, "{}", made.off);
        assert!(made.points[1] < made.points[0] / 3, "{:?}", made.points);
        let (c, _) = &made.piece;
        for k in 0..=400 {
            let p = at(f64::from(k) / 400.0);
            assert!(c.distance(p) <= 0.021, "{}", c.distance(p));
        }
    }

    #[test]
    fn a_corner_stays_and_a_single_line_is_told() {
        let line = |a: DVec3, b: DVec3| (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]);
        let a = line(DVec3::ZERO, DVec3::X * 30.0);
        let b = line(DVec3::X * 30.0, DVec3::new(30.0, 20.0, 0.0));
        let made = one_curve(&[a.clone(), b], 0.01).unwrap();
        assert!(made.piece.0.distance(DVec3::X * 30.0) < 1e-9);
        assert!(matches!(one_curve(&[a], 0.01), Err(GsdWireError::NoResult)));
    }
}
