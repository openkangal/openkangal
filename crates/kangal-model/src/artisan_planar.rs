// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves in space as the curves of a sketch in the plane they lie in
//! (artisan-core.md §12): what makes a closed curve a profile, whatever its
//! parts are.

use crate::artisan_geometry::Profile;
use crate::sketch::SketchEntity as Curve2;
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::{BsplineCurve, BsplineCurve2};
use kangal_kernel::curve::{Circle, Curve, Ellipse};
use kangal_kernel::geom::Plane;
use kangal_kernel::spline_shape::{SplineForm, SplineShape, MAX_CONTROL_DEGREE, WEIGHTS};
use kangal_kernel::tol;
use kangal_kernel::wireframe::Piece;
use std::f64::consts::TAU;

/// A piece whose plane is asked for.
enum Flat<'a> {
    Line([DVec3; 2]),
    Circle(&'a Circle),
    Ellipse(&'a Ellipse),
    Spline(BsplineCurve),
}

fn flat((curve, [t0, t1]): &Piece) -> Option<Flat<'_>> {
    let cut = |c: BsplineCurve| c.segment(*t0, *t1).ok().map(Flat::Spline);
    match curve {
        Curve::Line(l) => Some(Flat::Line([l.eval(*t0), l.eval(*t1)])),
        Curve::Circle(c) => Some(Flat::Circle(c)),
        Curve::Ellipse(e) => Some(Flat::Ellipse(e)),
        Curve::Spline(s) => cut(s.curve.lift(|q| s.lift(q))),
        Curve::Bspline(b) => cut((**b).clone()),
        Curve::Intersection(_) => None,
    }
}

/// The plane through `points`, or `given` when they lie in it.
fn plane_through(points: &[DVec3], given: Option<Plane>) -> Option<Plane> {
    let spanned = || {
        let o = *points.first()?;
        let mut along = points.iter().map(|p| *p - o);
        let x = along.find(|d| d.length() > tol::LINEAR)?.normalize();
        let mut across = points.iter().map(|p| x.cross(*p - o));
        let n = across.find(|n| n.length() > tol::LINEAR)?.normalize();
        Some(Plane {
            origin: o,
            x,
            y: n.cross(x),
        })
    };
    let plane = given.or_else(spanned)?;
    let n = plane.normal();
    let lies = |p: &DVec3| (*p - plane.origin).dot(n).abs() <= tol::LINEAR;
    points.iter().all(lies).then_some(plane)
}

/// The 2D profile of curves that lie in one plane; None when they do not, or
/// span none (straight lines on one line).
pub fn profile_of_pieces(pieces: &[Piece]) -> Option<Profile> {
    let mut points = Vec::new();
    let mut given = None;
    for piece in pieces {
        match flat(piece)? {
            Flat::Line(ends) => points.extend(ends),
            Flat::Circle(c) => {
                points.push(c.center);
                given.get_or_insert(Plane {
                    origin: c.center,
                    x: c.x,
                    y: c.y,
                });
            }
            Flat::Ellipse(e) => {
                points.push(e.center);
                given.get_or_insert(Plane {
                    origin: e.center,
                    x: e.x,
                    y: e.y,
                });
            }
            Flat::Spline(b) => points.extend(b.points()),
        }
    }
    profile_on(plane_through(&points, given)?, pieces)
}

/// The 2D profile, in `plane`, of curves that lie in it.
pub fn profile_on(plane: Plane, pieces: &[Piece]) -> Option<Profile> {
    let mut curves = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match flat(piece)? {
            Flat::Line([a, b]) => curves.push(Curve2::Line {
                a: on(&plane, a)?,
                b: on(&plane, b)?,
            }),
            Flat::Circle(c) => curves.push(circle(&plane, c, piece)?),
            Flat::Ellipse(e) => curves.push(ellipse(&plane, e, piece)?),
            Flat::Spline(b) => curves.extend(spline(&plane, &b)?),
        }
    }
    Some(Profile { plane, curves })
}

/// `p` in the coordinates of `plane`, when it lies on it.
fn on(plane: &Plane, p: DVec3) -> Option<DVec2> {
    let off = (p - plane.origin).dot(plane.normal()).abs();
    (off <= tol::LINEAR).then(|| plane.project(p))
}

/// The ends of a round piece with the normal `n`, counter-clockwise in
/// `plane`; None for its ends when it goes all round.
#[allow(clippy::type_complexity)]
fn ends(plane: &Plane, n: DVec3, (curve, [t0, t1]): &Piece) -> Option<Option<[DVec2; 2]>> {
    let up = plane.normal();
    if n.cross(up).length() > 1e-9 {
        return None;
    }
    if (t1 - t0 - TAU).abs() <= tol::PARAM {
        return Some(None);
    }
    let [a, b] = [on(plane, curve.eval(*t0))?, on(plane, curve.eval(*t1))?];
    Some(Some(if n.dot(up) > 0.0 { [a, b] } else { [b, a] }))
}

fn circle(plane: &Plane, c: &Circle, piece: &Piece) -> Option<Curve2> {
    let center = on(plane, c.center)?;
    Some(match ends(plane, c.x.cross(c.y), piece)? {
        None => Curve2::Circle {
            center,
            radius: c.radius,
        },
        Some([start, end]) => Curve2::Arc { center, start, end },
    })
}

fn ellipse(plane: &Plane, e: &Ellipse, piece: &Piece) -> Option<Curve2> {
    let center = on(plane, e.center)?;
    Some(Curve2::Ellipse {
        center,
        major: on(plane, e.center + e.x * e.a)? - center,
        minor: e.b,
        arc: ends(plane, e.x.cross(e.y), piece)?,
    })
}

/// A clamped B-spline by its control points: one curve where a sketch can hold
/// it so, else one for each of its spans.
fn spline(plane: &Plane, b: &BsplineCurve) -> Option<Vec<Curve2>> {
    if b.points().iter().any(|p| on(plane, *p).is_none()) {
        return None;
    }
    let flat = b.map_points(|p| plane.project(p));
    let is_closed = flat.start().distance(flat.end()) <= tol::LINEAR;
    if !is_closed && is_even(&flat) {
        return Some(vec![control(&flat)?]);
    }
    let mut spans = flat.bezier_segments();
    if let ([one], true) = (&spans[..], is_closed) {
        let [a, b] = one.domain();
        let halves = one.split(0.5 * (a + b)).ok()?;
        spans = vec![halves.0, halves.1];
    }
    spans.iter().map(control).collect()
}

/// Are its knots those a sketch gives a spline by control points: evenly
/// spread?
fn is_even(b: &BsplineCurve2) -> bool {
    let breaks = b.breaks();
    let spans = b.points().len() - b.degree();
    let [from, to] = b.domain();
    let at = |k: usize| from + (to - from) * k as f64 / spans as f64;
    let near = |(k, t): (usize, &f64)| (t - at(k)).abs() <= 1e-9 * (to - from);
    breaks.len() == spans + 1 && breaks.iter().enumerate().all(near)
}

fn control(b: &BsplineCurve2) -> Option<Curve2> {
    let degree = b.degree() as u32;
    let first = b.weight(0);
    let weights: Vec<f64> = match b.weights() {
        Some(all) => all.iter().map(|w| w / first).collect(),
        None => Vec::new(),
    };
    let fits = |w: &f64| (WEIGHTS[0]..=WEIGHTS[1]).contains(w);
    if degree > MAX_CONTROL_DEGREE || !weights.iter().all(fits) {
        return None;
    }
    Some(Curve2::Spline {
        points: b.points().to_vec(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: SplineShape {
            form: SplineForm::Control { degree },
            handles: Vec::new(),
            weights,
        },
    })
}

#[cfg(test)]
#[path = "artisan_planar_tests.rs"]
mod tests;
