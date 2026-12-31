// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners between curves in one plane (docs/design/surface-options.md §7):
//! an arc of a radius that touches two curves, with the curves cut where it
//! touches them, and every sharp corner of one curve rounded.

use super::beside::{touches, Element, STEPS};
use super::{plane_normal, GsdWireError};
use crate::curve::{Circle, Curve};
use crate::geom::Plane;
use crate::tol;
use crate::wireframe::Piece;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// Two directions within this angle (radians) make no corner.
const SMOOTH: f64 = 1e-4;

/// An arc that touches two curves.
#[derive(Clone, Debug)]
pub struct Corner {
    pub arc: Piece,
    /// The two curves up to the arc: the first runs into it, the second
    /// away from it.
    pub first: Vec<Piece>,
    pub second: Vec<Piece>,
}

/// `pieces` end to end, each running on from the one before.
pub fn ordered(pieces: &[Piece]) -> Result<Vec<Piece>, GsdWireError> {
    let mut left: Vec<Piece> = pieces.to_vec();
    if left.is_empty() {
        return Err(GsdWireError::Empty);
    }
    let run = take_run(&mut left);
    if left.is_empty() {
        Ok(run)
    } else {
        Err(GsdWireError::NotChained)
    }
}

/// The runs `pieces` make, each as [`ordered`] gives it.
pub fn chains(pieces: &[Piece]) -> Vec<Vec<Piece>> {
    let mut left: Vec<Piece> = pieces.to_vec();
    let mut out = Vec::new();
    while !left.is_empty() {
        out.push(take_run(&mut left));
    }
    out
}

/// Takes the first piece out of `left` (not empty) with all that run on
/// from it.
fn take_run(left: &mut Vec<Piece>) -> Vec<Piece> {
    let near = |p: DVec3, q: DVec3| p.distance(q) <= 10.0 * tol::LINEAR;
    let ends = |(c, [a, b]): &Piece| [c.eval(*a), c.eval(*b)];
    let turned = |(c, r): &Piece| c.reversed_over(*r);
    let mut out = std::collections::VecDeque::from([left.remove(0)]);
    loop {
        let (head, tail) = (ends(&out[0])[0], ends(&out[out.len() - 1])[1]);
        let next = left.iter().enumerate().find_map(|(i, p)| {
            let [a, b] = ends(p);
            if near(a, tail) {
                Some((i, true, false))
            } else if near(b, tail) {
                Some((i, true, true))
            } else if near(b, head) {
                Some((i, false, false))
            } else if near(a, head) {
                Some((i, false, true))
            } else {
                None
            }
        });
        let Some((i, behind, back)) = next else {
            return out.into();
        };
        let p = left.remove(i);
        let p = if back { turned(&p) } else { p };
        if behind {
            out.push_back(p);
        } else {
            out.push_front(p);
        }
    }
}

/// The arc about `centre` from `p` to `q`, the short way.
fn arc(plane: &Plane, centre: DVec2, p: DVec2, q: DVec2) -> Option<Piece> {
    let (a, b) = (p - centre, q - centre);
    let turn = a.perp_dot(b).atan2(a.dot(b));
    if turn.abs() <= 1e-9 {
        return None;
    }
    let lift = |v: DVec2| plane.x * v.x + plane.y * v.y;
    let x = lift(a).normalize();
    let up = plane.normal() * turn.signum();
    let c = Circle {
        center: plane.point(centre, 0.0),
        x,
        y: up.cross(x),
        radius: a.length(),
    };
    Some((Curve::Circle(c), [0.0, turn.abs().min(PI)]))
}

/// The direction an arc made by [`arc`] leaves its start, or reaches its
/// end.
pub(super) fn along((c, r): &Piece, end: usize) -> DVec3 {
    c.d1(r[end]).normalize_or_zero()
}

/// The part of `pieces` that runs into the parameter `t` of piece `k` in
/// the direction `way`: the part before it, or the part after it turned
/// round.
pub(super) fn up_to(pieces: &[Piece], k: usize, t: f64, way: DVec3) -> Vec<Piece> {
    let (c, [t0, t1]) = &pieces[k];
    let some = |a: f64, b: f64| c.eval(a).distance(c.eval(b)) > tol::LINEAR || (b - a) > PI;
    let mut out = Vec::new();
    if c.d1(t).dot(way) >= 0.0 {
        out.extend(pieces[..k].iter().cloned());
        if some(*t0, t) {
            out.push((c.clone(), [*t0, t]));
        }
    } else {
        out.extend((pieces[k + 1..].iter().rev()).map(|(c, r)| c.reversed_over(*r)));
        if some(t, *t1) {
            out.push(c.reversed_over([t, *t1]));
        }
    }
    out
}

/// The plane through the origin square to the unit `n`.
pub(super) fn plane_square_to(n: DVec3) -> Plane {
    let x = n.any_orthonormal_vector();
    Plane {
        origin: DVec3::ZERO,
        x,
        y: n.cross(x),
    }
}

/// The plane the curves lie in.
fn plane_of(pieces: &[Piece]) -> Result<Plane, GsdWireError> {
    let n = plane_normal(pieces).ok_or(GsdWireError::NotPlanar)?;
    let origin = pieces[0].0.eval(pieces[0].1[0]);
    let x = n.any_orthonormal_vector();
    Ok(Plane {
        origin,
        x,
        y: n.cross(x),
    })
}

/// An arc that touches two runs of curves, and where: piece and parameter.
#[derive(Clone, Debug)]
pub(super) struct Place {
    pub arc: Piece,
    pub first: (usize, f64),
    pub second: (usize, f64),
}

/// The arcs of `radius` that touch the curves `a` and `b`, which lie in one
/// plane, with the curves cut at them; the one nearest where the curves come
/// closest first.
pub fn corners(a: &[Piece], b: &[Piece], radius: f64) -> Result<Vec<Corner>, GsdWireError> {
    let (a, b) = (ordered(a)?, ordered(b)?);
    let all: Vec<Piece> = a.iter().chain(&b).cloned().collect();
    let found = places(&a, &b, radius, &plane_of(&all)?)?;
    Ok(found.into_iter().map(|p| cut(&a, &b, p)).collect())
}

/// The two runs up to the arc.
fn cut(a: &[Piece], b: &[Piece], at: Place) -> Corner {
    let first = up_to(a, at.first.0, at.first.1, along(&at.arc, 0));
    let second = up_to(b, at.second.0, at.second.1, -along(&at.arc, 1))
        .iter()
        .rev()
        .map(|(c, r)| c.reversed_over(*r))
        .collect();
    Corner {
        arc: at.arc,
        first,
        second,
    }
}

/// [`corners`] of two ordered runs in `plane`, not cut yet.
pub(super) fn places(
    a: &[Piece],
    b: &[Piece],
    radius: f64,
    plane: &Plane,
) -> Result<Vec<Place>, GsdWireError> {
    if !(radius.is_finite() && radius > tol::LINEAR) {
        return Err(GsdWireError::BadValue("radius"));
    }
    // Where the curves meet, or come nearest.
    let samples = |pieces: &[Piece]| -> Vec<DVec3> {
        pieces
            .iter()
            .flat_map(|(c, [t0, t1])| {
                (0..=STEPS).map(move |k| c.eval(t0 + (t1 - t0) * k as f64 / STEPS as f64))
            })
            .collect()
    };
    let (pa, pb) = (samples(a), samples(b));
    let meet = pa
        .iter()
        .flat_map(|p| pb.iter().map(move |q| (*p, *q)))
        .min_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1)))
        .map(|(p, q)| plane.project(0.5 * (p + q)))
        .ok_or(GsdWireError::Empty)?;
    let kept = |c: &Corner| -> f64 {
        let length = |v: &[Piece]| -> f64 {
            samples(v)
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .sum::<f64>()
        };
        length(&c.first) + length(&c.second)
    };
    let mut found: Vec<(f64, f64, Place)> = Vec::new();
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            for (s, t, c) in touches(&Element::curve(x, plane), &Element::curve(y, plane), radius) {
                let (p, q) = (x.0.eval(s), y.0.eval(t));
                let Some(arc) = arc(plane, c, plane.project(p), plane.project(q)) else {
                    continue;
                };
                let place = Place {
                    arc,
                    first: (i, s),
                    second: (j, t),
                };
                let corner = cut(a, b, place.clone());
                found.push((c.distance(meet), kept(&corner), place));
            }
        }
    }
    if found.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    // Of those as near, the one that keeps most of the curves.
    found.sort_by(|x, y| {
        if (x.0 - y.0).abs() <= 1e-3 * radius {
            y.1.total_cmp(&x.1)
        } else {
            x.0.total_cmp(&y.0)
        }
    });
    Ok(found.into_iter().map(|x| x.2).collect())
}

/// The pieces of `run` after which it turns sharply: its corners, in order.
fn turns(run: &[Piece]) -> Vec<usize> {
    let n = run.len();
    let end = |(c, r): &Piece, k: usize| c.eval(r[k]);
    let closed = n > 1 && end(&run[0], 0).distance(end(&run[n - 1], 1)) <= 10.0 * tol::LINEAR;
    let joints = if closed { n } else { n - 1 };
    (0..joints)
        .filter(|&k| {
            let (a, b) = (&run[k], &run[(k + 1) % n]);
            let u = a.0.d1(a.1[1]).normalize_or_zero();
            let v = b.0.d1(b.1[0]).normalize_or_zero();
            u.angle_between(v) > SMOOTH
        })
        .collect()
}

/// How many corners [`rounded`] finds.
pub fn count(pieces: &[Piece]) -> usize {
    ordered(pieces).map_or(0, |run| turns(&run).len())
}

/// The planar curve `pieces` with an arc of `radius` at every sharp corner.
/// The error names the corner (counted from 0 along the curve) whose arc
/// does not fit.
pub fn rounded(pieces: &[Piece], radius: f64) -> Result<Vec<Piece>, GsdWireError> {
    rounded_by(pieces, &|_| radius)
}

/// [`rounded`] with the radius of each corner; 0 leaves it sharp.
pub fn rounded_by(
    pieces: &[Piece],
    radius: &dyn Fn(usize) -> f64,
) -> Result<Vec<Piece>, GsdWireError> {
    let plane = plane_of(&ordered(pieces)?)?;
    joined(pieces, radius, &|a, b, radius| {
        let at = plane.project(a.0.eval(a.1[1]));
        // The arc nearest the corner that runs on from the one curve into
        // the other.
        let best = touches(
            &Element::curve(a, &plane),
            &Element::curve(b, &plane),
            radius,
        )
        .into_iter()
        .filter_map(|(s, t, c)| {
            let (p, q) = (a.0.eval(s), b.0.eval(t));
            let arc = arc(&plane, c, plane.project(p), plane.project(q))?;
            let runs_on =
                along(&arc, 0).dot(a.0.d1(s)) > 0.0 && along(&arc, 1).dot(b.0.d1(t)) > 0.0;
            runs_on.then_some((c.distance(at), s, t, arc))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0));
        Ok(best.map(|(_, s, t, arc)| (s, t, arc)))
    })
}

/// The arc between two curves that meet at a corner, with the parameters
/// they are cut at.
pub(super) type Between<'a> =
    dyn Fn(&Piece, &Piece, f64) -> Result<Option<(f64, f64, Piece)>, GsdWireError> + 'a;

/// `pieces` with what `between` gives for every sharp corner.
pub(super) fn joined(
    pieces: &[Piece],
    radius: &dyn Fn(usize) -> f64,
    between: &Between,
) -> Result<Vec<Piece>, GsdWireError> {
    let mut run = ordered(pieces)?;
    let n = run.len();
    let turns = turns(&run);
    if turns.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    let mut arcs: Vec<Option<Piece>> = vec![None; n];
    for (corner, k) in turns.into_iter().enumerate() {
        let radius = radius(corner);
        if radius == 0.0 {
            continue;
        }
        if !(radius.is_finite() && radius > tol::LINEAR) {
            return Err(GsdWireError::BadValue("radius"));
        }
        let next = (k + 1) % n;
        let (a, b) = (run[k].clone(), run[next].clone());
        let miss = GsdWireError::ConcaveCorner { joint: corner };
        let (s, t, arc) = match between(&a, &b, radius) {
            Ok(Some(found)) => found,
            Ok(None) | Err(GsdWireError::NoResult) => return Err(miss),
            Err(e) => return Err(e),
        };
        run[k].1[1] = s;
        run[next].1[0] = t;
        arcs[k] = Some(arc);
    }
    let mut out = Vec::new();
    for (p, arc) in run.into_iter().zip(arcs) {
        // A curve used up from both sides has no length left.
        if p.1[1] - p.1[0] > 1e-9 * TAU && p.0.eval(p.1[0]).distance(p.0.eval(p.1[1])) > tol::LINEAR
        {
            out.push(p);
        }
        out.extend(arc);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Line;

    fn line(a: DVec3, b: DVec3) -> Piece {
        (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
    }

    fn ends_meet(run: &[Piece]) {
        for w in run.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            assert!(a.0.eval(a.1[1]).distance(b.0.eval(b.1[0])) < 1e-6);
            let (u, v) = (a.0.d1(a.1[1]).normalize(), b.0.d1(b.1[0]).normalize());
            assert!(u.dot(v) > 1.0 - 1e-9, "{u} {v}");
        }
    }

    #[test]
    fn a_corner_between_two_lines_touches_both() {
        let a = line(DVec3::ZERO, DVec3::X * 50.0);
        let b = line(DVec3::X * 50.0, DVec3::new(50.0, 30.0, 0.0));
        let c = &corners(&[a], &[b], 8.0).unwrap()[0];
        let mut run = c.first.clone();
        run.push(c.arc.clone());
        run.extend(c.second.clone());
        ends_meet(&run);
        assert!(run[0].0.eval(run[0].1[1]).distance(DVec3::X * 42.0) < 1e-9);
    }

    #[test]
    fn crossing_lines_have_four_corners() {
        let a = line(DVec3::X * -50.0, DVec3::X * 50.0);
        let b = line(DVec3::Y * -30.0, DVec3::Y * 40.0);
        assert_eq!(corners(&[a], &[b], 5.0).unwrap().len(), 4);
    }

    #[test]
    fn every_corner_of_a_frame_is_rounded() {
        let p = [
            DVec3::ZERO,
            DVec3::X * 60.0,
            DVec3::new(60.0, 40.0, 0.0),
            DVec3::Y * 40.0,
        ];
        let frame: Vec<Piece> = (0..4).map(|k| line(p[k], p[(k + 1) % 4])).collect();
        let run = rounded(&frame, 6.0).unwrap();
        assert_eq!(run.len(), 8);
        ends_meet(&run);
        assert!(matches!(
            rounded(&frame, 25.0),
            Err(GsdWireError::ConcaveCorner { .. })
        ));
    }
}
