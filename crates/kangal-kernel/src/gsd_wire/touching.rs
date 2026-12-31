// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circles of a plane that touch given elements (docs/design/wireframe.md,
//! Circle): two elements with a radius, three elements, or one element from a
//! centre. An element is a curve the circle is tangent to, or a point it goes
//! through; a curve is touched between its ends, not on its extension.
//!
//! **Three elements.** Every circle touching the first curve at a parameter
//! and meeting the second one square to its radius is known in closed form;
//! those are looked for along the first curve and from each of them Newton's
//! method runs on the four unknowns: the three places and the radius. All
//! circles are returned, the smallest first, so that the circle inside a
//! triangle comes before the three outside it.

use super::beside::{touches, Element, STEPS};
use super::{plane_of, samples, GsdWireError};
use crate::curve::Circle;
use crate::geom::Plane;
use crate::tol;
use crate::wireframe::Piece;
use glam::{DVec2, DVec3};

/// An element a circle touches.
#[derive(Clone, Debug)]
pub enum Touched {
    /// The circle goes through it.
    Point(DVec3),
    /// The circle is tangent to one of the pieces.
    Curve(Vec<Piece>),
}

/// A circle and where it touches the elements, in their order. Its first axis
/// points at the first touching point.
#[derive(Clone, Debug)]
pub struct Touching {
    pub circle: Circle,
    pub at: Vec<DVec3>,
}

/// A circle in the plane: its centre, radius and touching points.
struct Found {
    center: DVec2,
    radius: f64,
    at: Vec<DVec2>,
}

/// The circles of `radius` that touch both elements, the nearest to them
/// first.
pub fn touching_two(
    elements: [&Touched; 2],
    support: Option<Plane>,
    radius: f64,
) -> Result<Vec<Touching>, GsdWireError> {
    if !(radius.is_finite() && radius > tol::LINEAR) {
        return Err(GsdWireError::BadValue("radius"));
    }
    let plane = plane_for(&elements, support)?;
    if let [Touched::Point(a), Touched::Point(b)] = elements {
        let (a, b) = (plane.project(*a), plane.project(*b));
        return finished(&plane, through_two(a, b, radius)?);
    }
    let mut found = Vec::new();
    for a in seen(elements[0], &plane) {
        for b in seen(elements[1], &plane) {
            for (s, t, center) in touches(&a, &b, radius) {
                let at = vec![a.at(s), b.at(t)];
                keep(&mut found, Found { center, radius, at });
            }
        }
    }
    // All are as large: the one whose touching points are closest first.
    let apart = |f: &Found| f.at[0].distance(f.at[1]);
    found.sort_by(|a, b| apart(a).total_cmp(&apart(b)).then(by_place(a, b)));
    finished(&plane, found)
}

/// The circles that touch all three elements, the smallest first.
pub fn touching_three(
    elements: [&Touched; 3],
    support: Option<Plane>,
) -> Result<Vec<Touching>, GsdWireError> {
    let plane = plane_for(&elements, support)?;
    // Curves first: the search runs along one.
    let mut order = [0, 1, 2];
    order.sort_by_key(|&k| matches!(elements[k], Touched::Point(_)));
    if let Touched::Point(_) = elements[order[0]] {
        return Err(GsdWireError::BadValue("a curve among the elements"));
    }
    let [first, second, third] = order.map(|k| seen(elements[k], &plane));
    let mut found = Vec::new();
    for a in &first {
        for b in &second {
            for c in &third {
                for (center, radius, places) in touch_all(&[*a, *b, *c]) {
                    let mut at = vec![DVec2::ZERO; 3];
                    at[order[0]] = a.at(places[0]);
                    at[order[1]] = b.at(places[1]);
                    at[order[2]] = c.at(places[2]);
                    keep(&mut found, Found { center, radius, at });
                }
            }
        }
    }
    found.sort_by(|a, b| {
        if (a.radius - b.radius).abs() <= 1e-6 * a.radius {
            by_place(a, b)
        } else {
            a.radius.total_cmp(&b.radius)
        }
    });
    finished(&plane, found)
}

/// The circles about `center` that touch the element, the smallest first.
pub fn touching_from(
    center: DVec3,
    element: &Touched,
    support: Option<Plane>,
) -> Result<Vec<Touching>, GsdWireError> {
    let middle = Touched::Point(center);
    let plane = plane_for(&[&middle, element], support)?;
    let center = plane.project(center);
    let mut found = Vec::new();
    for e in seen(element, &plane) {
        let places = match e {
            Element::Point(_) => vec![0.0],
            Element::Curve { .. } => feet(&e, center),
        };
        for t in places {
            let at = e.at(t);
            let radius = at.distance(center);
            if radius > tol::LINEAR {
                keep(
                    &mut found,
                    Found {
                        center,
                        radius,
                        at: vec![at],
                    },
                );
            }
        }
    }
    found.sort_by(|a, b| a.radius.total_cmp(&b.radius));
    finished(&plane, found)
}

/// The elements as the search sees them: a point, or every piece of a curve.
fn seen<'a>(element: &'a Touched, plane: &'a Plane) -> Vec<Element<'a>> {
    match element {
        Touched::Point(p) => vec![Element::Point(plane.project(*p))],
        Touched::Curve(pieces) => pieces.iter().map(|p| Element::curve(p, plane)).collect(),
    }
}

/// The plane the elements lie in: parallel to the support when there is one.
fn plane_for(elements: &[&Touched], support: Option<Plane>) -> Result<Plane, GsdWireError> {
    let mut points = Vec::new();
    for e in elements {
        match e {
            Touched::Point(p) => points.push(*p),
            Touched::Curve(pieces) => points.extend(samples(pieces, 32)),
        }
    }
    let first = *points.first().ok_or(GsdWireError::Empty)?;
    let Some(support) = support else {
        let (_, n) = plane_of(&points).ok_or(GsdWireError::NotPlanar)?;
        let x = n.any_orthonormal_vector();
        return Ok(Plane {
            origin: first,
            x,
            y: n.cross(x),
        });
    };
    let n = support.normal().normalize();
    if (points.iter()).any(|p| (*p - first).dot(n).abs() > 10.0 * tol::LINEAR) {
        return Err(GsdWireError::NotPlanar);
    }
    let x = support.x.normalize();
    Ok(Plane {
        origin: first,
        x,
        y: n.cross(x),
    })
}

fn by_place(a: &Found, b: &Found) -> std::cmp::Ordering {
    let d = a.center - b.center;
    if d.x.abs() > 1e-6 {
        d.x.total_cmp(&0.0)
    } else {
        d.y.total_cmp(&0.0)
    }
}

/// `f` into the list, unless the same circle is there.
fn keep(found: &mut Vec<Found>, f: Found) {
    let same = |g: &Found| {
        g.center.distance(f.center) <= tol::LINEAR && (g.radius - f.radius).abs() <= tol::LINEAR
    };
    if !found.iter().any(same) {
        found.push(f);
    }
}

fn finished(plane: &Plane, found: Vec<Found>) -> Result<Vec<Touching>, GsdWireError> {
    if found.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    let lift = |f: Found| {
        let center = plane.point(f.center, 0.0);
        let at: Vec<DVec3> = f.at.iter().map(|p| plane.point(*p, 0.0)).collect();
        let x = (at[0] - center).normalize();
        Touching {
            circle: Circle {
                center,
                x,
                y: plane.normal().normalize().cross(x),
                radius: f.radius,
            },
            at,
        }
    };
    Ok(found.into_iter().map(lift).collect())
}

/// The two circles of `radius` through two points (one when they are a
/// diameter apart).
fn through_two(a: DVec2, b: DVec2, radius: f64) -> Result<Vec<Found>, GsdWireError> {
    let half = 0.5 * a.distance(b);
    if half <= tol::LINEAR {
        return Err(GsdWireError::BadValue("points apart"));
    }
    if half > radius + tol::LINEAR {
        return Ok(Vec::new());
    }
    let square = (b - a).perp() / (2.0 * half);
    let away = (radius * radius - half * half).max(0.0).sqrt();
    let mut found = Vec::new();
    for side in [1.0, -1.0] {
        keep(
            &mut found,
            Found {
                center: 0.5 * (a + b) + square * away * side,
                radius,
                at: vec![a, b],
            },
        );
    }
    Ok(found)
}

/// Where a curve is square to the way to `from`.
fn feet(curve: &Element, from: DVec2) -> Vec<f64> {
    // The part of the way to `from` along the curve.
    let along = |t: f64| Some((from - curve.at(t)).perp_dot(curve.normal(t)?));
    let mut out = Vec::new();
    let mut before = along(curve.step(0));
    // Square at the very start.
    if before.is_some_and(|v| v.abs() <= 1e-9) {
        out.push(curve.step(0));
    }
    for k in 1..=STEPS {
        let here = along(curve.step(k));
        if let (Some(a), Some(b)) = (before, here) {
            if b.abs() <= 1e-9 {
                out.push(curve.step(k));
            } else if a.abs() > 1e-9 && a.signum() != b.signum() {
                let (mut lo, mut hi) = (curve.step(k - 1), curve.step(k));
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    match along(mid) {
                        Some(v) if v.signum() == a.signum() => lo = mid,
                        _ => hi = mid,
                    }
                }
                out.push(0.5 * (lo + hi));
            }
        }
        before = here;
    }
    out
}

/// Every circle touching the three elements, of which the first is a curve:
/// centre, radius and the places.
fn touch_all(e: &[Element; 3]) -> Vec<(DVec2, f64, [f64; 3])> {
    let mut out: Vec<(DVec2, f64, [f64; 3])> = Vec::new();
    let places: Vec<(DVec2, Option<DVec2>)> = (0..=STEPS)
        .map(|k| (e[1].at(e[1].step(k)), e[1].normal(e[1].step(k))))
        .collect();
    for i in 0..=STEPS {
        let t = e[0].step(i);
        let (p, Some(n)) = (e[0].at(t), e[0].normal(t)) else {
            continue;
        };
        for (u, r) in from_first(&e[1], &places, p, n) {
            let center = p + n * r;
            let thirds = match e[2] {
                Element::Point(q) => vec![(center - q).to_angle()],
                Element::Curve { .. } => feet_near(&e[2], center),
            };
            for w in thirds {
                let Some((c, r, at)) = refine(e, [t, u, w], center, r) else {
                    continue;
                };
                let known = out.iter().any(|o| o.0.distance(c) <= tol::LINEAR);
                if !known && (0..3).all(|k| e[k].holds(at[k])) {
                    out.push((c, r, at));
                }
            }
        }
    }
    out
}

/// The circles touching a curve at `p`, with their centre along the unit
/// normal `n`, that also touch `second`: its place there and the signed
/// radius along `n`.
fn from_first(
    second: &Element,
    places: &[(DVec2, Option<DVec2>)],
    p: DVec2,
    n: DVec2,
) -> Vec<(f64, f64)> {
    // Equally far from p and q: |p + n r - q| = |r|.
    let radius = |q: DVec2| {
        let d = p - q;
        let across = 2.0 * n.dot(d);
        (across.abs() > 1e-9 * d.length()).then(|| -d.length_squared() / across)
    };
    if let Element::Point(q) = second {
        let made = radius(*q).map(|r| ((p + n * r - *q).to_angle(), r));
        return made.into_iter().collect();
    }
    let slant = |k: usize| {
        let (q, m) = places[k];
        let r = radius(q)?;
        Some((((p + n * r) - q).perp_dot(m?), r))
    };
    let mut out = Vec::new();
    let mut before = slant(0);
    for k in 1..places.len() {
        let here = slant(k);
        if let (Some((a, ra)), Some((b, rb))) = (before, here) {
            // A sign change with the radius running through infinity is none.
            if a.signum() != b.signum() && ra.signum() == rb.signum() {
                let x = a / (a - b);
                let t = second.step(k - 1) + (second.step(k) - second.step(k - 1)) * x;
                out.push((t, ra + (rb - ra) * x));
            }
        }
        before = here;
    }
    out
}

/// The places of [`feet`], roughly: a start for [`refine`].
fn feet_near(curve: &Element, from: DVec2) -> Vec<f64> {
    let along = |t: f64| curve.normal(t).map(|n| (from - curve.at(t)).perp_dot(n));
    let mut out = Vec::new();
    let mut before = along(curve.step(0));
    for k in 1..=STEPS {
        let here = along(curve.step(k));
        if let (Some(a), Some(b)) = (before, here) {
            if a.signum() != b.signum() {
                let x = if a == b { 0.5 } else { a / (a - b) };
                out.push(curve.step(k - 1) + (curve.step(k) - curve.step(k - 1)) * x);
            }
        }
        before = here;
    }
    out
}

/// The circle touching all three elements next to the places `at`, by
/// Newton's method on the places and the radius.
fn refine(
    e: &[Element; 3],
    mut at: [f64; 3],
    center: DVec2,
    radius: f64,
) -> Option<(DVec2, f64, [f64; 3])> {
    let mut r = radius.abs();
    let mut side = [1.0; 3];
    for k in 0..3 {
        side[k] = (center - e[k].at(at[k])).dot(e[k].normal(at[k])?).signum();
    }
    for _ in 0..40 {
        let mut spot = [(DVec2::ZERO, DVec2::ZERO); 3];
        let mut out = [DVec2::ZERO; 3];
        for k in 0..3 {
            spot[k] = e[k].beside(at[k], side[k] * r)?;
            out[k] = e[k].normal(at[k])? * side[k];
        }
        let (g, h) = (spot[1].0 - spot[0].0, spot[2].0 - spot[0].0);
        if g.length().max(h.length()) <= 1e-10 * (1.0 + r) {
            return (r > tol::LINEAR).then_some((spot[0].0, r, at));
        }
        // How the two gaps follow the three places and the radius.
        let row = |k: usize, pick: fn(DVec2) -> f64, gap: DVec2| {
            let mut row = [0.0; 5];
            row[0] = -pick(spot[0].1);
            row[k] = pick(spot[k].1);
            row[3] = pick(out[k] - out[0]);
            row[4] = -pick(gap);
            row
        };
        let x = |v: DVec2| v.x;
        let y = |v: DVec2| v.y;
        let step = solve([row(1, x, g), row(1, y, g), row(2, x, h), row(2, y, h)])?;
        for k in 0..3 {
            at[k] += step[k];
        }
        r += step[3];
        if !(r.is_finite() && r > 0.0 && at.iter().all(|t| t.is_finite())) {
            return None;
        }
    }
    None
}

/// Four equations in four unknowns, the right side in the last column.
fn solve(mut m: [[f64; 5]; 4]) -> Option<[f64; 4]> {
    for c in 0..4 {
        let best = (c..4).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
        if m[best][c].abs() <= 1e-14 {
            return None;
        }
        m.swap(c, best);
        let lead = m[c];
        for (k, row) in m.iter_mut().enumerate() {
            if k != c {
                let f = row[c] / lead[c];
                for (v, l) in row.iter_mut().zip(lead) {
                    *v -= f * l;
                }
            }
        }
    }
    let out = [0, 1, 2, 3].map(|k| m[k][4] / m[k][k]);
    out.iter().all(|v| v.is_finite()).then_some(out)
}

#[cfg(test)]
#[path = "touching_tests.rs"]
mod touching_tests;
