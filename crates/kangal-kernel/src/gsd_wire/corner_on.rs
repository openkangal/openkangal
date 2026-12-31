// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corners on a curved support (docs/design/surface-options.md §18).
//!
//! The middle of the corner is the place of the support as far from the one
//! curve as from the other, the radius in a straight line. The corner itself
//! is the line of the support at the radius from that middle: it touches
//! both curves where they come nearest to the middle, because there the
//! curve, the support and the ball of the radius share one direction.

use super::corner::{along, joined, ordered, up_to, Corner};
use super::fitted::fitted;
use super::GsdWireError;
use crate::curve_on_surface::support::Support;
use crate::tol;
use crate::wireframe::Piece;
use glam::{DMat2, DVec2, DVec3};

/// Samples along a piece.
const SAMPLES: usize = 48;
/// How far off the support a curve on it may lie: what a fitted curve is
/// off by, and a little.
const OFF: f64 = 1e-3;
/// Steps towards the middle of a corner.
const STEPS: usize = 60;

/// A place on a chain: the piece and its parameter.
#[derive(Clone, Copy)]
struct Foot {
    piece: usize,
    t: f64,
    p: DVec3,
}

/// The place of `pieces` nearest `p`.
fn foot(pieces: &[Piece], p: DVec3) -> Option<Foot> {
    pieces
        .iter()
        .enumerate()
        .map(|(piece, (c, [a, b]))| {
            let t = c.project_in(p, *a, *b);
            Foot {
                piece,
                t,
                p: c.eval(t),
            }
        })
        .min_by(|x, y| x.p.distance(p).total_cmp(&y.p.distance(p)))
}

/// Is `f` between the ends of its piece?
fn inside(pieces: &[Piece], f: &Foot) -> bool {
    let [a, b] = pieces[f.piece].1;
    let eps = 1e-9 * (b - a).abs();
    f.t > a + eps && f.t < b - eps
}

fn samples(pieces: &[Piece]) -> Vec<DVec3> {
    pieces
        .iter()
        .flat_map(|(c, [a, b])| {
            (0..=SAMPLES).map(move |k| c.eval(a + (b - a) * k as f64 / SAMPLES as f64))
        })
        .collect()
}

/// Where two chains meet or come nearest.
fn nearest(a: &[Piece], b: &[Piece]) -> Option<(Foot, Foot)> {
    let start = samples(a)
        .into_iter()
        .filter_map(|p| foot(b, p).map(|f| (p, f.p.distance(p))))
        .min_by(|x, y| x.1.total_cmp(&y.1))?
        .0;
    let mut at = foot(a, start)?;
    let mut to = foot(b, at.p)?;
    for _ in 0..STEPS {
        let next = foot(a, to.p)?;
        let moved = next.p.distance(at.p);
        at = next;
        to = foot(b, at.p)?;
        if moved <= 1e-3 * tol::LINEAR {
            break;
        }
    }
    Some((at, to))
}

/// The middle of the corner reached from `start`, with the places it
/// touches.
fn middle(
    a: &[Piece],
    b: &[Piece],
    radius: f64,
    on: &Support,
    start: DVec3,
) -> Option<(DVec3, DVec3, Foot, Foot)> {
    let mut spot = on.nearest(start)?;
    for _ in 0..STEPS {
        let c = spot.point;
        let (p, q) = (foot(a, c)?, foot(b, c)?);
        let (da, db) = (c.distance(p.p), c.distance(q.p));
        let left = DVec2::new(da - radius, db - radius);
        if left.abs().max_element() <= 1e-9 {
            return (inside(a, &p) && inside(b, &q)).then_some((c, spot.normal, p, q));
        }
        let x = spot.normal.any_orthonormal_vector();
        let y = spot.normal.cross(x);
        let way = |f: &Foot| (c - f.p).try_normalize();
        let (u, v) = (way(&p)?, way(&q)?);
        let m = DMat2::from_cols(
            DVec2::new(u.dot(x), v.dot(x)),
            DVec2::new(u.dot(y), v.dot(y)),
        );
        if m.determinant().abs() <= 1e-9 {
            return None;
        }
        let step = -(m.inverse() * left);
        let step = step.clamp_length_max(0.5 * radius);
        spot = on.nearest(c + x * step.x + y * step.y)?;
    }
    None
}

/// The line of the support at `radius` from `c`, from `p` to `q` the short
/// way.
fn round(
    on: &Support,
    (c, n): (DVec3, DVec3),
    radius: f64,
    [p, q]: [DVec3; 2],
    tangents: [DVec3; 2],
) -> Result<Piece, GsdWireError> {
    let flat = |v: DVec3| (v - n * v.dot(n)).try_normalize();
    let (Some(x), Some(z)) = (flat(p - c), flat(q - c)) else {
        return Err(GsdWireError::NoResult);
    };
    let y = n.cross(x);
    let turn = z.dot(y).atan2(z.dot(x));
    if turn.abs() <= 1e-6 {
        return Err(GsdWireError::NoResult);
    }
    let lift = |v: DVec3| (v.dot(n) / radius).clamp(-1.0, 1.0).asin();
    let (up_p, up_q) = (lift(p - c), lift(q - c));
    let at = |s: f64| -> Option<DVec3> {
        if s <= 0.0 {
            return Some(p);
        }
        if s >= 1.0 {
            return Some(q);
        }
        let e = x * (turn * s).cos() + y * (turn * s).sin();
        let point = |up: f64| c + (e * up.cos() + n * up.sin()) * radius;
        let off = |up: f64| {
            let r = point(up);
            on.nearest(r).map(|f| (r - f.point).dot(f.normal))
        };
        let (mut a, mut b) = (up_p + (up_q - up_p) * s, up_p + (up_q - up_p) * s + 1e-4);
        let (mut fa, mut fb) = (off(a)?, off(b)?);
        for _ in 0..40 {
            if fb.abs() <= 1e-3 * tol::LINEAR || (fb - fa).abs() <= f64::MIN_POSITIVE {
                break;
            }
            let next = b - fb * (b - a) / (fb - fa);
            (a, fa) = (b, fb);
            b = next.clamp(-1.5, 1.5);
            fb = off(b)?;
        }
        (fb.abs() <= tol::LINEAR).then(|| point(b))
    };
    fitted(&at, tangents.map(Some))
}

/// The corners of `radius` that touch the curves `a` and `b`, which lie on
/// `on`, with the curves cut at them; the one nearest where the curves come
/// closest first.
///
/// Errors: `BadValue("radius")`, `BadValue("off_support")`, `NotChained`,
/// `NoResult`.
pub fn corners_on(
    a: &[Piece],
    b: &[Piece],
    radius: f64,
    on: &Support,
) -> Result<Vec<Corner>, GsdWireError> {
    if !(radius.is_finite() && radius > tol::LINEAR) {
        return Err(GsdWireError::BadValue("radius"));
    }
    let (a, b) = (ordered(a)?, ordered(b)?);
    if !samples(&a)
        .iter()
        .chain(&samples(&b))
        .all(|&p| on.holds(p, OFF))
    {
        return Err(GsdWireError::BadValue("off_support"));
    }
    let (p, q) = nearest(&a, &b).ok_or(GsdWireError::Empty)?;
    let meet = 0.5 * (p.p + q.p);
    let spot = on.nearest(meet).ok_or(GsdWireError::NoResult)?;
    let laid = |pieces: &[Piece], f: &Foot| {
        let d = pieces[f.piece].0.d1(f.t);
        (d - spot.normal * d.dot(spot.normal)).try_normalize()
    };
    let (Some(u), Some(v)) = (laid(&a, &p), laid(&b, &q)) else {
        return Err(GsdWireError::NoResult);
    };
    let mut found: Vec<(f64, DVec3, Corner)> = Vec::new();
    for (su, sv) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        // The middle as it would be between two straight lines in the plane
        // that touches the support where they meet.
        let (x, y) = (u * su, v * sv);
        let half = 0.5 * x.angle_between(y);
        let Some(between) = (x + y).try_normalize().filter(|_| half > 1e-3) else {
            continue;
        };
        let start = meet + between * radius / half.sin();
        let Some((c, n, p, q)) = middle(&a, &b, radius, on, start) else {
            continue;
        };
        if found.iter().any(|f| f.1.distance(c) <= 10.0 * tol::LINEAR) {
            continue;
        }
        // Which way round the corner runs: from the one curve to the other.
        let ahead = |pieces: &[Piece], f: &Foot, way: DVec3| {
            let d = pieces[f.piece].0.d1(f.t).normalize_or_zero();
            if d.dot(way) < 0.0 {
                -d
            } else {
                d
            }
        };
        let side = |r: DVec3| r - n * r.dot(n);
        let (r, s) = (side(p.p - c), side(q.p - c));
        let turn = r.cross(s).dot(n).signum();
        let ends = [
            ahead(&a, &p, n.cross(r) * turn),
            ahead(&b, &q, n.cross(s) * turn),
        ];
        let Ok(arc) = round(on, (c, n), radius, [p.p, q.p], ends) else {
            continue;
        };
        let first = up_to(&a, p.piece, p.t, along(&arc, 0));
        let second = up_to(&b, q.piece, q.t, -along(&arc, 1))
            .iter()
            .rev()
            .map(|(c, r)| c.reversed_over(*r))
            .collect();
        found.push((c.distance(meet), c, Corner { arc, first, second }));
    }
    if found.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    Ok(found.into_iter().map(|x| x.2).collect())
}

/// The curve `pieces` on `on` with every sharp corner rounded by the radius
/// `radius` gives for it (0 leaves it sharp).
pub fn rounded_on(
    pieces: &[Piece],
    radius: &dyn Fn(usize) -> f64,
    on: &Support,
) -> Result<Vec<Piece>, GsdWireError> {
    joined(pieces, radius, &|a, b, radius| {
        let all = corners_on(std::slice::from_ref(a), std::slice::from_ref(b), radius, on)?;
        // The one that runs on from the one curve into the other.
        Ok(all.into_iter().find_map(|c| {
            let (curve, [from, to]) = &c.arc;
            let s = a.0.project_in(curve.eval(*from), a.1[0], a.1[1]);
            let t = b.0.project_in(curve.eval(*to), b.1[0], b.1[1]);
            let runs_on =
                along(&c.arc, 0).dot(a.0.d1(s)) > 0.0 && along(&c.arc, 1).dot(b.0.d1(t)) > 0.0;
            runs_on.then_some((s, t, c.arc))
        }))
    })
}
