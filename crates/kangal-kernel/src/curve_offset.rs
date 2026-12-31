// SPDX-License-Identifier: AGPL-3.0-or-later
//! Offset of curves on a plane (Parallel Curve on a planar
//! support, where the geodesic and the Euclidean distance agree).
//!
//! A chain of pieces lying on the plane is moved sideways in the plane by a
//! constant distance: positive to the left of the travel seen from the
//! plane's normal. Lines stay lines and circles in the plane stay circles
//! (their radius changes by the distance); any other curve becomes a cubic
//! B-spline through offset points with the offset end tangents.
//!
//! Where two pieces meet at a corner, the offsets either leave a gap (the
//! offset lies outside the turn), closed as [`Corners`] says (the
//! Parallel corner type), or cross (inside the turn), where both are
//! trimmed back to their crossing.

use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::{Circle, Curve, Line};
use crate::tol;
use crate::wireframe::{Piece, WireError};
use glam::DVec3;
use std::sync::Arc;

/// Samples of a free-form piece: the cubic through them follows the true
/// offset within a few 1e-6 of the piece's size on smooth curves.
const SAMPLES: usize = 96;

/// What closes the gap outside a corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corners {
    /// An arc of the distance about the corner.
    #[default]
    Round,
    /// Both parallels gone on straight until they meet; a turn of more than
    /// [`SHARPEST`] becomes round.
    Sharp,
}

/// Radians: the point of a sharper corner would lie many times the distance
/// away.
pub const SHARPEST: f64 = 2.6;

/// [`parallel_in_plane_with`] round corners.
pub fn parallel_in_plane(
    pieces: &[Piece],
    origin: DVec3,
    normal: DVec3,
    distance: f64,
) -> Result<Vec<Piece>, WireError> {
    parallel_in_plane_with(pieces, origin, normal, distance, Corners::Round)
}

/// The offset of `pieces` (a chain, each starting where the one before
/// ends, or a single piece; closed when the last ends at the first) in the
/// plane through `origin` with unit `normal`, by `distance`.
///
/// Errors: no pieces or a zero distance (`Empty`, `BadValue("distance")`),
/// a piece off the plane (`BadValue("off_support")`), pieces that do not
/// follow each other (`BadValue("chain")`), a circle that would shrink to
/// nothing (`BadValue("radius")`), an inside corner whose offsets do not
/// meet within their pieces (`BadValue("corner")`), a failed fit (`Fit`).
pub fn parallel_in_plane_with(
    pieces: &[Piece],
    origin: DVec3,
    normal: DVec3,
    distance: f64,
    corners: Corners,
) -> Result<Vec<Piece>, WireError> {
    if pieces.is_empty() {
        return Err(WireError::Empty);
    }
    if !distance.is_finite() || distance.abs() <= tol::LINEAR {
        return Err(WireError::BadValue("distance"));
    }
    let n = normal
        .try_normalize()
        .ok_or(WireError::BadValue("normal"))?;
    let size = pieces
        .iter()
        .flat_map(|(c, [a, b])| [c.eval(*a), c.eval(*b)])
        .map(|p| (p - origin).length())
        .fold(1.0f64, f64::max);
    let on_plane = |p: DVec3| ((p - origin).dot(n)).abs() <= 1e-6 * size;
    for (curve, [t0, t1]) in pieces {
        if !(0..=8).all(|i| on_plane(curve.eval(t0 + (t1 - t0) * i as f64 / 8.0))) {
            return Err(WireError::BadValue("off_support"));
        }
    }
    let mut moved = pieces
        .iter()
        .map(|p| offset_piece(p, n, distance))
        .collect::<Result<Vec<_>, _>>()?;
    let count = pieces.len();
    let closed = count > 1 && {
        let (first, [s, _]) = &pieces[0];
        let (last, [_, e]) = &pieces[count - 1];
        first.eval(*s).distance(last.eval(*e)) <= 1e-6 * size
    };
    // The joint before piece k (k = 0: the closing joint of a closed
    // chain): curves to insert, or the two offsets trimmed.
    let mut fillers: Vec<Vec<Piece>> = vec![Vec::new(); count];
    let joints: Vec<(usize, usize)> = (1..count)
        .map(|k| (k - 1, k))
        .chain(closed.then_some((count - 1, 0)))
        .collect();
    for (a, b) in joints {
        let (prev, [_, e]) = &pieces[a];
        let next = &pieces[b];
        match joint(prev, *e, next, n, distance, size, corners)? {
            Joint::Smooth => {}
            Joint::Filled(list) => fillers[b] = list,
            Joint::Trim => trim(&mut moved, a, b, size)?,
        }
    }
    let mut out = Vec::new();
    for (k, piece) in moved.into_iter().enumerate() {
        if k > 0 {
            out.append(&mut fillers[k]);
        }
        out.push(piece);
    }
    out.append(&mut fillers[0]);
    Ok(out)
}

/// The signed distance at which the offset of `pieces` passes `point`.
///
/// Errors: `BadValue("through")` when the point lies off the plane, on the
/// curve or beside one of its open ends.
pub fn distance_through_in_plane(
    pieces: &[Piece],
    origin: DVec3,
    normal: DVec3,
    point: DVec3,
    corners: Corners,
) -> Result<f64, WireError> {
    let none = WireError::BadValue("through");
    let n = normal
        .try_normalize()
        .ok_or(WireError::BadValue("normal"))?;
    let near = 1e-6 * (1.0 + point.distance(origin));
    if (point - origin).dot(n).abs() > near {
        return Err(none);
    }
    // The nearest point of the curve; every piece whose end it is counts.
    let feet: Vec<(usize, f64, DVec3)> = pieces
        .iter()
        .enumerate()
        .map(|(k, (c, [a, b]))| {
            let t = c.project_in(point, a.min(*b), a.max(*b));
            (k, t, c.eval(t))
        })
        .collect();
    let d = (feet.iter().map(|f| f.2.distance(point))).fold(f64::INFINITY, f64::min);
    if !(d > 10.0 * tol::LINEAR) {
        return Err(none);
    }
    let mut beside: Option<f64> = None;
    let mut met = 0;
    for (k, t, foot) in feet {
        if foot.distance(point) > d + near {
            continue;
        }
        let (c, [a, b]) = &pieces[k];
        let left = side(c, t, n)? * if b < a { -1.0 } else { 1.0 };
        let away = (point - foot).dot(left);
        if (away.abs() - d).abs() <= near {
            return Ok(away);
        }
        met += 1;
        if beside.is_none_or(|x| away.abs() > x.abs()) {
            beside = Some(away);
        }
    }
    // Beside a corner: outside both pieces.
    match (beside, corners) {
        (Some(away), Corners::Sharp) if met > 1 => Ok(away),
        (Some(away), Corners::Round) if met > 1 => Ok(d * away.signum()),
        _ => Err(none),
    }
}

/// The side direction (unit, in the plane) at `t` of `curve`.
fn side(curve: &Curve, t: f64, n: DVec3) -> Result<DVec3, WireError> {
    n.cross(curve.d1(t))
        .try_normalize()
        .ok_or(WireError::BadValue("tangent"))
}

fn offset_piece(piece: &Piece, n: DVec3, d: f64) -> Result<Piece, WireError> {
    let (curve, [t0, t1]) = piece;
    let (t0, t1) = (*t0, *t1);
    match curve {
        Curve::Line(l) => {
            let s = side(curve, t0, n)?;
            Ok((
                Curve::Line(Line {
                    origin: l.origin + s * d,
                    dir: l.dir,
                }),
                [t0, t1],
            ))
        }
        Curve::Circle(c) if c.normal().cross(n).length() <= 1e-9 => {
            let p = curve.eval(t0);
            let u = (p - c.center) / c.radius;
            let r = c.radius + d * side(curve, t0, n)?.dot(u).signum();
            if r <= tol::LINEAR {
                return Err(WireError::BadValue("radius"));
            }
            Ok((Curve::Circle(Circle { radius: r, ..*c }), [t0, t1]))
        }
        _ => {
            let at =
                |t: f64| -> Result<DVec3, WireError> { Ok(curve.eval(t) + side(curve, t, n)? * d) };
            let points = (0..=SAMPLES)
                .map(|i| at(t0 + (t1 - t0) * i as f64 / SAMPLES as f64))
                .collect::<Result<Vec<_>, _>>()?;
            // The offset of a planar curve runs parallel to it: the same
            // tangent direction at both ends.
            let opts = Interpolation {
                start_tangent: Some(curve.d1(t0)),
                end_tangent: Some(curve.d1(t1)),
                ..Default::default()
            };
            let b = BsplineCurve::interpolate(&points, &opts)
                .map_err(|e| WireError::Fit(e.to_string()))?;
            let dom = b.domain();
            Ok((Curve::Bspline(Arc::new(b)), dom))
        }
    }
}

enum Joint {
    /// The chain is tangent there: the offsets meet.
    Smooth,
    /// Outside the turn: what closes the gap.
    Filled(Vec<Piece>),
    /// Inside the turn: the offsets cross and are trimmed.
    Trim,
}

/// The joint between the offsets of `prev` (ending at `e`) and `next`.
fn joint(
    prev: &Curve,
    e: f64,
    next: &Piece,
    n: DVec3,
    d: f64,
    size: f64,
    corners: Corners,
) -> Result<Joint, WireError> {
    let (curve, [s, _]) = next;
    let c = prev.eval(e);
    if c.distance(curve.eval(*s)) > 1e-6 * size {
        return Err(WireError::BadValue("chain"));
    }
    let a = side(prev, e, n)?;
    let b = side(curve, *s, n)?;
    if a.distance(b) <= 1e-9 {
        return Ok(Joint::Smooth);
    }
    // Turning left (towards +side) with the offset on the left: inside.
    let turn = prev.d1(e).cross(curve.d1(*s)).dot(n);
    if turn * d > 0.0 {
        return Ok(Joint::Trim);
    }
    if corners == Corners::Sharp && a.angle_between(b) < SHARPEST {
        // Both go on along their tangents to c + d (a + b) / (1 + a·b).
        let tip = c + (a + b) * (d / (1.0 + a.dot(b)));
        let to = |p: DVec3, q: DVec3| (Curve::Line(Line::through(p, q)), [0.0, p.distance(q)]);
        return Ok(Joint::Filled(vec![to(c + a * d, tip), to(tip, c + b * d)]));
    }
    // The arc from c + a·d to c + b·d about c, the short way, in the plane.
    let x = a * d.signum();
    let y = n.cross(x) * if turn > 0.0 { 1.0 } else { -1.0 };
    let to = b * d.signum();
    let end = to.dot(y).atan2(to.dot(x));
    let end = if end < 0.0 {
        end + std::f64::consts::TAU
    } else {
        end
    };
    let circle = Circle {
        center: c,
        x,
        y,
        radius: d.abs(),
    };
    Ok(Joint::Filled(vec![(Curve::Circle(circle), [0.0, end])]))
}

/// Trims the offsets `a` (at its end) and `b` (at its start) back to where
/// they cross, found by Gauss-Newton from the corner.
fn trim(moved: &mut [Piece], a: usize, b: usize, size: f64) -> Result<(), WireError> {
    let (p, [p0, p1]) = moved[a].clone();
    let (q, [q0, q1]) = moved[b].clone();
    let (mut u, mut v) = (p1, q0);
    let mut met = false;
    for _ in 0..60 {
        let f = p.eval(u) - q.eval(v);
        if f.length() <= 1e-10 * size {
            met = true;
            break;
        }
        let (da, db) = (p.d1(u), -q.d1(v));
        let (aa, ab, bb) = (da.dot(da), da.dot(db), db.dot(db));
        let det = aa * bb - ab * ab;
        if det.abs() <= 1e-24 * aa.max(bb).max(1.0).powi(2) {
            break;
        }
        let (ra, rb) = (-da.dot(f), -db.dot(f));
        u += (bb * ra - ab * rb) / det;
        v += (aa * rb - ab * ra) / det;
        if !(u.is_finite() && v.is_finite()) {
            break;
        }
    }
    let slack_p = 1e-9 * (p1 - p0).abs().max(1.0);
    let slack_q = 1e-9 * (q1 - q0).abs().max(1.0);
    if !met || u <= p0 + slack_p || u > p1 + slack_p || v < q0 - slack_q || v >= q1 - slack_q {
        return Err(WireError::BadValue("corner"));
    }
    moved[a].1[1] = u.min(p1);
    moved[b].1[0] = v.max(q0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wireframe::length;

    fn line(a: DVec3, b: DVec3) -> Piece {
        (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
    }

    fn total(pieces: &[Piece]) -> f64 {
        pieces.iter().map(|(c, [a, b])| length(c, *a, *b)).sum()
    }

    #[test]
    fn lines_and_arcs_keep_their_kind_and_corners_get_arcs() {
        let (o, a, b) = (
            DVec3::ZERO,
            DVec3::new(40.0, 0.0, 0.0),
            DVec3::new(40.0, 30.0, 0.0),
        );
        let chain = [line(o, a), line(a, b)];
        // To the right (outside the left turn): two lines and a quarter arc.
        let out = parallel_in_plane(&chain, DVec3::ZERO, DVec3::Z, -5.0).unwrap();
        assert_eq!(out.len(), 3);
        assert!(matches!(out[1].0, Curve::Circle(_)));
        let want = 70.0 + 2.5 * std::f64::consts::PI;
        assert!((total(&out) - want).abs() < 1e-9, "{}", total(&out));
        // To the left (inside): the two lines trimmed to their crossing.
        let out = parallel_in_plane(&chain, DVec3::ZERO, DVec3::Z, 5.0).unwrap();
        assert_eq!(out.len(), 2);
        let (c, [_, e]) = &out[0];
        assert!(c.eval(*e).distance(DVec3::new(35.0, 5.0, 0.0)) < 1e-9);
        assert!((total(&out) - 60.0).abs() < 1e-9);
        // A closed square inward: four lines, each 10 shorter.
        let p = [
            DVec3::ZERO,
            DVec3::new(30.0, 0.0, 0.0),
            DVec3::new(30.0, 30.0, 0.0),
            DVec3::new(0.0, 30.0, 0.0),
        ];
        let square: Vec<Piece> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
        let out = parallel_in_plane(&square, DVec3::ZERO, DVec3::Z, 5.0).unwrap();
        assert_eq!(out.len(), 4);
        assert!((total(&out) - 80.0).abs() < 1e-9);
        // Outward: four lines and four arcs.
        let out = parallel_in_plane(&square, DVec3::ZERO, DVec3::Z, -5.0).unwrap();
        assert_eq!(out.len(), 8);
        let want = 120.0 + 10.0 * std::f64::consts::PI;
        assert!((total(&out) - want).abs() < 1e-9);
        // A circle grows or shrinks; too far inside is refused.
        let circle = Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            radius: 10.0,
        };
        let whole = [(Curve::Circle(circle), [0.0, std::f64::consts::TAU])];
        let out = parallel_in_plane(&whole, DVec3::ZERO, DVec3::Z, 3.0).unwrap();
        assert!(matches!(out[0].0, Curve::Circle(c) if (c.radius - 7.0).abs() < 1e-12));
        assert!(matches!(
            parallel_in_plane(&whole, DVec3::ZERO, DVec3::Z, 12.0),
            Err(WireError::BadValue("radius"))
        ));
        // Off the plane: refused.
        let high = [line(DVec3::Z, DVec3::new(10.0, 0.0, 5.0))];
        assert!(matches!(
            parallel_in_plane(&high, DVec3::ZERO, DVec3::Z, 1.0),
            Err(WireError::BadValue("off_support"))
        ));
    }

    #[test]
    fn sharp_corners_and_the_distance_through_a_point() {
        let p = [
            DVec3::ZERO,
            DVec3::new(30.0, 0.0, 0.0),
            DVec3::new(30.0, 30.0, 0.0),
            DVec3::new(0.0, 30.0, 0.0),
        ];
        let square: Vec<Piece> = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
        // Outward by 5 a square of 40 stays a square.
        let out = parallel_in_plane_with(&square, DVec3::ZERO, DVec3::Z, -5.0, Corners::Sharp);
        assert!((total(&out.unwrap()) - 160.0).abs() < 1e-9);
        let through = |q: DVec3, corners| {
            distance_through_in_plane(&square, DVec3::ZERO, DVec3::Z, q, corners)
        };
        for corners in [Corners::Round, Corners::Sharp] {
            let inside = through(DVec3::new(12.0, 4.0, 0.0), corners).unwrap();
            let outside = through(DVec3::new(12.0, -4.0, 0.0), corners).unwrap();
            assert!((inside - 4.0).abs() < 1e-9 && (outside + 4.0).abs() < 1e-9);
        }
        // Beside a corner by 3 and 4: 5 to a round one, 4 to a sharp one.
        let beside = DVec3::new(33.0, -4.0, 0.0);
        assert!((through(beside, Corners::Round).unwrap() + 5.0).abs() < 1e-9);
        assert!((through(beside, Corners::Sharp).unwrap() + 4.0).abs() < 1e-9);
        // Beside an open end no parallel passes.
        let open = distance_through_in_plane(
            &square[..1],
            DVec3::ZERO,
            DVec3::Z,
            DVec3::new(-3.0, 4.0, 0.0),
            Corners::Round,
        );
        assert_eq!(open.err(), Some(WireError::BadValue("through")));
    }

    #[test]
    fn a_free_form_curve_is_offset_within_a_tight_tolerance() {
        let pts: Vec<DVec3> = (0..6)
            .map(|i| {
                let x = i as f64 * 10.0;
                DVec3::new(x, 8.0 * (x / 15.0).sin(), 0.0)
            })
            .collect();
        let b = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
        let dom = b.domain();
        let src = Curve::Bspline(Arc::new(b));
        let out = parallel_in_plane(&[(src.clone(), dom)], DVec3::ZERO, DVec3::Z, 2.0).unwrap();
        let (c, [t0, t1]) = &out[0];
        for i in 0..=40 {
            let p = c.eval(t0 + (t1 - t0) * i as f64 / 40.0);
            let t = src.project_in(p, dom[0], dom[1]);
            let gap = src.eval(t).distance(p);
            assert!((gap - 2.0).abs() < 1e-4, "{gap}");
        }
    }
}
