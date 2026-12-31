// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wireframe of Surface Design beyond lines, circles and
//! projections (docs/design/gsd-wireframe-2.md): curves built from other
//! curves and surfaces, and the extreme points of elements.
//!
//! - [`curve_offset_3d`]: a curve moved square to a pulling direction
//!   (3D Curve Offset), convex corners rounded, concave ones
//!   trimmed.
//! - [`combine`]: the curve where the extrusions of two curves meet
//!   (Combine).
//! - [`reflect_lines`]: the curves of a surface where the normal makes a
//!   given angle with a direction (Reflect Line).
//! - [`spine`]: a curve through stations, square to each station's plane
//!   (Spine).
//! - [`isoparametric`]: the curve of a face at a constant parameter
//!   through a point (Isoparametric Curve).
//! - [`spiral`]: a planar Archimedean spiral (Spiral).
//! - [`extremum`] and [`extremum_polar`]: the point of an element extreme
//!   along up to three directions, or in radius or angle about an origin
//!   (Extremum and Extremum Polar).
//! - [`between`](between::between): the part of a run between two points.
//! - [`corner`]: arcs that touch two curves of a plane (Corner).
//! - [`corner_on`]: the same on a curved support.
//! - [`corner_seen`]: the same for curves that share no plane, seen along a
//!   direction; [`corner_soft`]: corners whose bend grows evenly.
//! - [`spring`]: a coil of several parts; [`shortest`]: the shortest way over a
//!   surface; [`one_curve`]: a run of curves as one light curve.
//! - [`crossing`]: curves as the pieces between their crossings, and the
//!   outline of them all.
//! - [`smooth`]: corners and jumps of curvature taken out of a run of curves
//!   within a deviation (Curve Smooth); [`smooth_even`]: the whole
//!   run as one curve with an even bend.
//!
//! Exact where the curve has an exact form (lines, arcs); otherwise a cubic
//! B-spline through exact points, refined until it is within
//! [`FIT_TOL`](crate::wireframe::FIT_TOL) of the exact curve.

mod beside;
pub mod between;
pub mod corner;
pub mod corner_on;
#[cfg(test)]
mod corner_on_tests;
pub mod corner_seen;
pub mod corner_soft;
pub mod crossing;
#[cfg(test)]
mod crossing_tests;
mod fitted;
pub mod one_curve;
pub mod shortest;
pub mod smooth;
pub mod smooth_even;
pub mod spring;
#[cfg(test)]
mod tests;
pub mod touching;

pub use fitted::fitted;

use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{FaceId, Solid};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use crate::wireframe::{self as kw, Piece, Side, Target, WireError};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::fmt;
use std::sync::Arc;

/// Why a wireframe operation made nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum GsdWireError {
    /// Nothing to work on.
    Empty,
    BadValue(&'static str),
    /// The pieces do not form one chain.
    NotChained,
    /// The curve runs along the pulling direction at some point (3D Curve
    /// Offset): there is no square direction there.
    AlongPull,
    /// The offset is larger than a radius of curvature on its concave
    /// side: the result would fold.
    Fold,
    /// The offsets of two pieces meeting at a concave corner do not meet.
    ConcaveCorner {
        joint: usize,
    },
    /// The two directions (or curve planes) are parallel.
    Parallel,
    /// A curve is not planar where a plane is needed (a Combine normal to
    /// the curves, an Extremum Polar contour).
    NotPlanar,
    /// The result is empty.
    NoResult,
    /// Several points are equally extreme: another direction decides.
    NotUnique,
    Wire(WireError),
    Fit(String),
}

impl fmt::Display for GsdWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GsdWireError::Empty => write!(f, "nothing to work on"),
            GsdWireError::BadValue(w) => write!(f, "bad value: {w}"),
            GsdWireError::NotChained => write!(f, "the curves do not form one chain"),
            GsdWireError::AlongPull => write!(f, "the curve runs along the pulling direction"),
            GsdWireError::Fold => write!(f, "the offset folds the curve"),
            GsdWireError::ConcaveCorner { joint } => {
                write!(f, "the offsets do not meet at concave corner {joint}")
            }
            GsdWireError::Parallel => write!(f, "the directions are parallel"),
            GsdWireError::NotPlanar => write!(f, "the curve is not planar"),
            GsdWireError::NoResult => write!(f, "the result is empty"),
            GsdWireError::NotUnique => write!(f, "several points are equally extreme"),
            GsdWireError::Wire(e) => write!(f, "{e}"),
            GsdWireError::Fit(e) => write!(f, "fit failed: {e}"),
        }
    }
}

impl std::error::Error for GsdWireError {}

impl From<WireError> for GsdWireError {
    fn from(e: WireError) -> Self {
        match e {
            WireError::NoResult => GsdWireError::NoResult,
            WireError::Fit(s) => GsdWireError::Fit(s),
            e => GsdWireError::Wire(e),
        }
    }
}

fn unit(d: DVec3, what: &'static str) -> Result<DVec3, GsdWireError> {
    if !d.is_finite() || d.length() <= tol::PARAM {
        return Err(GsdWireError::BadValue(what));
    }
    Ok(d.normalize())
}

/// The pieces as one chain of B-splines, in order.
fn chained(pieces: &[Piece]) -> Result<crate::gsd_surface::Chain, GsdWireError> {
    if pieces.is_empty() {
        return Err(GsdWireError::Empty);
    }
    crate::gsd_surface::chain(pieces).map_err(|e| match e {
        crate::gsd_surface::SurfError::NotChained => GsdWireError::NotChained,
        crate::gsd_surface::SurfError::Empty => GsdWireError::Empty,
        e => GsdWireError::Fit(e.to_string()),
    })
}

/// The unit normal of the plane a set of curves lies in; `None` when the
/// points span no plane or do not lie in one.
pub fn plane_normal(pieces: &[Piece]) -> Option<DVec3> {
    let pts = samples(pieces, 32);
    plane_of(&pts).map(|(_, n)| n)
}

/// Points along every piece, its ends included.
fn samples(pieces: &[Piece], per: usize) -> Vec<DVec3> {
    let mut out = Vec::new();
    for (c, [a, b]) in pieces {
        for i in 0..=per {
            out.push(c.eval(a + (b - a) * i as f64 / per as f64));
        }
    }
    out
}

/// The centroid and unit normal of the plane through `pts`, if they lie
/// in one (within ten times the linear tolerance) and span it.
fn plane_of(pts: &[DVec3]) -> Option<(DVec3, DVec3)> {
    if pts.len() < 3 {
        return None;
    }
    let c = pts.iter().copied().sum::<DVec3>() / pts.len() as f64;
    // The widest pair of directions from the centroid.
    let far = pts
        .iter()
        .copied()
        .max_by(|a, b| a.distance(c).total_cmp(&b.distance(c)))?;
    let e1 = (far - c).try_normalize()?;
    let n = pts
        .iter()
        .map(|p| e1.cross(*p - c))
        .max_by(|a, b| a.length().total_cmp(&b.length()))?;
    if n.length() <= 1e-9 * (far - c).length().max(1.0) {
        return None;
    }
    let n = n.normalize();
    let off = pts
        .iter()
        .map(|p| (*p - c).dot(n).abs())
        .fold(0.0, f64::max);
    (off <= 10.0 * tol::LINEAR).then_some((c, n))
}

// ---------------------------------------------------------------------
// 3D Curve Offset

/// The curve `distance` away from the chain, square to `pull` (3D
/// Curve Offset): every point moves by `distance` along `pull × T`, `T`
/// the tangent there, so it keeps its height along `pull`. A convex corner
/// between pieces gets an arc about the corner (radius `|distance|`); the
/// offsets at a concave corner are trimmed where they meet. Refused when
/// the curve runs along `pull`, or folds (the distance reaches a radius of
/// curvature of the curve seen along `pull`, on its concave side).
pub fn curve_offset_3d(
    pieces: &[Piece],
    pull: DVec3,
    distance: f64,
) -> Result<Vec<Piece>, GsdWireError> {
    let u = unit(pull, "pulling direction")?;
    if !distance.is_finite() || distance.abs() <= tol::LINEAR {
        return Err(GsdWireError::BadValue("offset"));
    }
    let chain = chained(pieces)?;
    let d = distance;
    let mut out: Vec<Piece> = Vec::new();
    for c in &chain.curves {
        let [a, b] = c.domain();
        // Seen along the pull: the tangent and the turn.
        let n = 64;
        for k in 0..=n {
            let t = a + (b - a) * k as f64 / n as f64;
            let [_, d1, d2] = c.ders(t);
            let p1 = d1 - u * d1.dot(u);
            if p1.length() <= 1e-9 * d1.length().max(1e-12) {
                return Err(GsdWireError::AlongPull);
            }
            let p2 = d2 - u * d2.dot(u);
            let kappa = p1.cross(p2).dot(u) / p1.length().powi(3);
            if d * kappa >= 1.0 - 1e-9 {
                return Err(GsdWireError::Fold);
            }
        }
        let curve = Curve::Bspline(Arc::new(c.clone()));
        let foot = |t: f64| -> Option<DVec3> {
            let side = u.cross(curve.d1(t)).try_normalize()?;
            Some(curve.eval(t) + side * d)
        };
        let straight = c.degree() == 1 && c.points().len() == 2;
        out.push(match (straight, foot(a), foot(b)) {
            // A line stays a line.
            (true, Some(p), Some(q)) => (Curve::Line(Line::through(p, q)), [0.0, p.distance(q)]),
            _ => kw::fit(&foot, a, b, false)?,
        });
    }
    // The joints: tangent ones meet, convex ones get an arc, concave ones
    // are trimmed.
    let joints = if chain.closed {
        chain.curves.len()
    } else {
        chain.curves.len() - 1
    };
    let mut arcs: Vec<(usize, Piece)> = Vec::new();
    for j in 0..joints {
        let k = (j + 1) % chain.curves.len();
        let (c1, c2) = (&chain.curves[j], &chain.curves[k]);
        let corner = c1.end();
        let t1 = c1.end_tangent();
        let t2 = c2.start_tangent();
        let e1 = out[j].0.eval(out[j].1[1]);
        let s2 = out[k].0.eval(out[k].1[0]);
        if e1.distance(s2) <= 10.0 * tol::LINEAR {
            continue;
        }
        // Turning left about the pull with a positive offset (to the
        // left) puts the offset inside the corner.
        let turn = t1.cross(t2).dot(u);
        if turn * d > 0.0 {
            let (o1, o2) = (out[j].clone(), out[k].clone());
            let hits =
                crate::intersect::curve_curve_in(&o1.0, o1.1, &o2.0, o2.1).unwrap_or_default();
            let best = hits
                .hits
                .iter()
                .min_by(|a, b| {
                    a.point
                        .distance(corner)
                        .total_cmp(&b.point.distance(corner))
                })
                .ok_or(GsdWireError::ConcaveCorner { joint: j })?;
            out[j].1[1] = best.ta;
            out[k].1[0] = best.tb;
            if out[j].1[1] - out[j].1[0] <= tol::PARAM || out[k].1[1] - out[k].1[0] <= tol::PARAM {
                return Err(GsdWireError::ConcaveCorner { joint: j });
            }
        } else {
            // The arc about the corner from `e1` to `s2`, square to the
            // pull (both lie at the corner's height).
            let x = (e1 - corner).normalize();
            let to = s2 - corner;
            let y = (to - x * x.dot(to))
                .try_normalize()
                .ok_or(GsdWireError::ConcaveCorner { joint: j })?;
            let angle = x.angle_between(to.normalize());
            arcs.push((
                j,
                (
                    Curve::Circle(Circle {
                        center: corner,
                        x,
                        y,
                        radius: d.abs(),
                    }),
                    [0.0, angle],
                ),
            ));
        }
    }
    // The arcs go after their joint's first piece.
    for (j, arc) in arcs.into_iter().rev() {
        out.insert(j + 1, arc);
    }
    Ok(out)
}

// ---------------------------------------------------------------------
// Combine

/// The ruled face of `piece` swept along `dir` from `-reach` to `reach`.
fn extrusion_face(piece: &Piece, dir: DVec3, reach: f64) -> Result<Solid, GsdWireError> {
    let c = crate::gsd_surface::to_bspline(piece).map_err(|e| GsdWireError::Fit(e.to_string()))?;
    let n = c.points().len();
    let mut points = Vec::with_capacity(2 * n);
    for p in c.points() {
        points.push(*p - dir * reach);
        points.push(*p + dir * reach);
    }
    let weights = c
        .weights()
        .map(|w| w.iter().flat_map(|&x| [x, x]).collect::<Vec<_>>());
    let s = BsplineSurface::new(
        [c.degree(), 1],
        [c.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
        [n, 2],
        points,
        weights,
    )
    .map_err(|e| GsdWireError::Fit(e.to_string()))?;
    let dom = c.domain();
    crate::body::surface_patch(&Surface::Bspline(Arc::new(s)), dom, [0.0, 1.0])
        .map_err(|e| GsdWireError::Fit(e.to_string()))
}

/// The curve where the extrusion of `a` along `da` meets the extrusion of
/// `b` along `db` (Combine): seen along `da` it is `a`, seen along
/// `db` it is `b`. Refused for parallel directions and when the
/// extrusions do not meet in a curve.
pub fn combine(a: &[Piece], da: DVec3, b: &[Piece], db: DVec3) -> Result<Vec<Piece>, GsdWireError> {
    if a.is_empty() || b.is_empty() {
        return Err(GsdWireError::Empty);
    }
    let da = unit(da, "first direction")?;
    let db = unit(db, "second direction")?;
    if da.cross(db).length() <= 1e-9 {
        return Err(GsdWireError::Parallel);
    }
    let pts = samples(a, 8)
        .into_iter()
        .chain(samples(b, 8))
        .collect::<Vec<_>>();
    let (lo, hi) = pts.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let reach = 2.0 * (hi - lo).length() + 10.0;
    let fa: Vec<Solid> = a
        .iter()
        .map(|p| extrusion_face(p, da, reach))
        .collect::<Result<_, _>>()?;
    let fb: Vec<Solid> = b
        .iter()
        .map(|p| extrusion_face(p, db, reach))
        .collect::<Result<_, _>>()?;
    let ta: Vec<Target> = fa.iter().map(|s| Target::Face(s, 0)).collect();
    let tb: Vec<Target> = fb.iter().map(|s| Target::Face(s, 0)).collect();
    let section = kw::section(&ta, &tb)?;
    if section.curves.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    Ok(section.curves)
}

// ---------------------------------------------------------------------
// Reflect Line

/// Grid cells of the first look at a face's level set.
const REFLECT_GRID: usize = 48;

/// The face's outward normal at `uv`.
fn outward(chart: &FaceChart, uv: DVec2) -> DVec3 {
    let n = chart.surface.normal(uv);
    if chart.reversed {
        -n
    } else {
        n
    }
}

/// `uv` moved onto the level set `g = 0` by Newton steps along the
/// gradient (finite differences in the parameter plane).
fn onto_level(g: &dyn Fn(DVec2) -> f64, mut uv: DVec2, scale: DVec2) -> Option<DVec2> {
    for _ in 0..40 {
        let v = g(uv);
        if v.abs() <= 1e-13 {
            return Some(uv);
        }
        let h = scale * 1e-6;
        let gu = (g(uv + DVec2::new(h.x, 0.0)) - g(uv - DVec2::new(h.x, 0.0))) / (2.0 * h.x);
        let gv = (g(uv + DVec2::new(0.0, h.y)) - g(uv - DVec2::new(0.0, h.y))) / (2.0 * h.y);
        let grad = DVec2::new(gu, gv);
        let l2 = grad.length_squared();
        if l2 <= 1e-30 || !l2.is_finite() {
            return None;
        }
        let step = grad * (v / l2);
        uv -= step;
        if step.length() <= 1e-14 * scale.length().max(1.0) {
            return Some(uv);
        }
    }
    (g(uv).abs() <= 1e-9).then_some(uv)
}

/// The level-set polylines of `g` over the grid (parameter points), each
/// with whether it closes.
fn contours(g: &dyn Fn(DVec2) -> f64, lo: DVec2, hi: DVec2, n: usize) -> Vec<(Vec<DVec2>, bool)> {
    let at = |i: usize, j: usize| {
        DVec2::new(
            lo.x + (hi.x - lo.x) * i as f64 / n as f64,
            lo.y + (hi.y - lo.y) * j as f64 / n as f64,
        )
    };
    let vals: Vec<Vec<f64>> = (0..=n)
        .map(|i| (0..=n).map(|j| g(at(i, j))).collect())
        .collect();
    // Grid edges by key: horizontal (i, j)-(i+1, j) and vertical
    // (i, j)-(i, j+1); a crossing on each edge with a sign change.
    let key_h = |i: usize, j: usize| (i * (n + 1) + j) * 2;
    let key_v = |i: usize, j: usize| (i * (n + 1) + j) * 2 + 1;
    let mut crossing = std::collections::HashMap::new();
    let mut cross = |k: usize, a: DVec2, b: DVec2, va: f64, vb: f64| -> Option<usize> {
        if (va > 0.0) == (vb > 0.0) {
            return None;
        }
        crossing.entry(k).or_insert_with(|| {
            // Bisection along the grid edge.
            let (mut x, mut y, mut fx) = (a, b, va);
            for _ in 0..60 {
                let m = 0.5 * (x + y);
                let fm = g(m);
                if (fm > 0.0) == (fx > 0.0) {
                    x = m;
                    fx = fm;
                } else {
                    y = m;
                }
            }
            0.5 * (x + y)
        });
        Some(k)
    };
    let mut segs: Vec<[usize; 2]> = Vec::new();
    for i in 0..n {
        for j in 0..n {
            let (v00, v10, v01, v11) = (
                vals[i][j],
                vals[i + 1][j],
                vals[i][j + 1],
                vals[i + 1][j + 1],
            );
            // The cell's sides in turn: bottom, right, top, left.
            let sides = [
                cross(key_h(i, j), at(i, j), at(i + 1, j), v00, v10),
                cross(key_v(i + 1, j), at(i + 1, j), at(i + 1, j + 1), v10, v11),
                cross(key_h(i, j + 1), at(i, j + 1), at(i + 1, j + 1), v01, v11),
                cross(key_v(i, j), at(i, j), at(i, j + 1), v00, v01),
            ];
            let hit: Vec<usize> = sides.iter().flatten().copied().collect();
            match hit.len() {
                2 => segs.push([hit[0], hit[1]]),
                4 => {
                    // A saddle: the centre's sign pairs the sides.
                    let c = g(0.5 * (at(i, j) + at(i + 1, j + 1)));
                    let s = sides.map(|x| x.unwrap_or(0));
                    if (c > 0.0) == (v00 > 0.0) {
                        segs.push([s[0], s[1]]);
                        segs.push([s[2], s[3]]);
                    } else {
                        segs.push([s[0], s[3]]);
                        segs.push([s[1], s[2]]);
                    }
                }
                _ => {}
            }
        }
    }
    // Chain the segments through shared crossings.
    let mut by_key: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for (s, [a, b]) in segs.iter().enumerate() {
        by_key.entry(*a).or_default().push(s);
        by_key.entry(*b).or_default().push(s);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    for s0 in 0..segs.len() {
        if used[s0] {
            continue;
        }
        used[s0] = true;
        let mut keys = std::collections::VecDeque::from([segs[s0][0], segs[s0][1]]);
        // Grow at the back, then at the front.
        for front in [false, true] {
            loop {
                let end = if front { keys[0] } else { keys[keys.len() - 1] };
                let next = by_key[&end].iter().copied().find(|&s| !used[s]);
                let Some(s) = next else { break };
                used[s] = true;
                let other = if segs[s][0] == end {
                    segs[s][1]
                } else {
                    segs[s][0]
                };
                if front {
                    keys.push_front(other);
                } else {
                    keys.push_back(other);
                }
            }
        }
        let closed = keys.len() > 3 && keys[0] == keys[keys.len() - 1];
        if closed {
            keys.pop_back();
        }
        let pts: Vec<DVec2> = keys.iter().map(|k| crossing[k]).collect();
        out.push((pts, closed));
    }
    out
}

/// The exact level-set curve near a parameter polyline, fitted, and the
/// parts of it on the face.
fn level_curve(
    chart: &FaceChart,
    g: &dyn Fn(DVec2) -> f64,
    poly: &[DVec2],
    closed: bool,
    scale: DVec2,
) -> Result<Vec<Piece>, GsdWireError> {
    let s = &chart.surface;
    let mut pts: Vec<DVec2> = poly.to_vec();
    if closed {
        pts.push(poly[0]);
    }
    if pts.len() < 2 {
        return Ok(Vec::new());
    }
    // Arc length of the polyline in space.
    let mut len = vec![0.0];
    for w in pts.windows(2) {
        let l = len[len.len() - 1] + s.eval(w[0]).distance(s.eval(w[1]));
        len.push(l);
    }
    let total = len[len.len() - 1];
    if total <= 10.0 * tol::LINEAR {
        return Ok(Vec::new());
    }
    let foot = |t: f64| -> Option<DVec3> {
        let k = len.partition_point(|&l| l < t).clamp(1, pts.len() - 1);
        let (a, b) = (len[k - 1], len[k]);
        let w = if b > a { (t - a) / (b - a) } else { 0.0 };
        let uv = pts[k - 1].lerp(pts[k], w.clamp(0.0, 1.0));
        let uv = onto_level(g, uv, scale)?;
        Some(s.eval(uv))
    };
    let piece = kw::fit(&foot, 0.0, total, closed)?;
    let side = |x: DVec3| match chart.contains(x) {
        Where::In => Side::In,
        Where::On | Where::Near => Side::On,
        Where::Out => Side::Out,
    };
    Ok(kw::runs(&piece.0, piece.1[0], piece.1[1], &side)
        .into_iter()
        .map(|r| (piece.0.clone(), r))
        .collect())
}

/// The curves of the faces where `n · dir = level` (`n` the outward
/// normal, `dir` a unit direction): a Reflect Line with the angle
/// between the normal and the direction (`level = cos angle`), or
/// between the tangent plane and the direction (`level = sin angle`).
/// Refused when no face has such points.
pub fn reflect_lines(
    faces: &[(&Solid, FaceId)],
    dir: DVec3,
    level: f64,
) -> Result<Vec<Piece>, GsdWireError> {
    let d = unit(dir, "direction")?;
    reflected(faces, &|_| d, level)
}

/// [`reflect_lines`] with the direction from each place of the surface to
/// the point `source`: a lamp or an eye there.
pub fn reflect_lines_from(
    faces: &[(&Solid, FaceId)],
    source: DVec3,
    level: f64,
) -> Result<Vec<Piece>, GsdWireError> {
    if !source.is_finite() {
        return Err(GsdWireError::BadValue("source"));
    }
    reflected(faces, &|p| (source - p).normalize_or_zero(), level)
}

fn reflected(
    faces: &[(&Solid, FaceId)],
    towards: &dyn Fn(DVec3) -> DVec3,
    level: f64,
) -> Result<Vec<Piece>, GsdWireError> {
    if faces.is_empty() {
        return Err(GsdWireError::Empty);
    }
    if !level.is_finite() || level.abs() > 1.0 {
        return Err(GsdWireError::BadValue("angle"));
    }
    let mut out = Vec::new();
    for &(solid, f) in faces {
        let face = solid.faces.get(f).ok_or(GsdWireError::Empty)?;
        let chart = FaceChart::new(&solid.vertices, &solid.edges, face)
            .map_err(|e| GsdWireError::Fit(e.to_string()))?;
        let g = |uv: DVec2| outward(&chart, uv).dot(towards(chart.surface.eval(uv))) - level;
        let (lo, hi) = (chart.lo, chart.hi);
        let scale = (hi - lo).abs().max(DVec2::splat(1e-9));
        for (poly, closed) in contours(&g, lo, hi, REFLECT_GRID) {
            out.extend(level_curve(&chart, &g, &poly, closed, scale)?);
        }
    }
    if out.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    Ok(out)
}

// ---------------------------------------------------------------------
// Spine

/// The curve through the stations' points, square to each station's plane
/// (Spine): a C1 cubic, one Hermite span between two stations,
/// its tangent at each station the station's normal, turned to run on
/// towards the next station.
pub fn spine(stations: &[(DVec3, DVec3)]) -> Result<Piece, GsdWireError> {
    if stations.len() < 2 {
        return Err(GsdWireError::Empty);
    }
    let n = stations.len();
    let mut tangents = Vec::with_capacity(n);
    for (i, &(p, normal)) in stations.iter().enumerate() {
        let t = unit(normal, "section plane")?;
        let ahead = if i + 1 < n {
            stations[i + 1].0 - p
        } else {
            p - stations[i - 1].0
        };
        if ahead.length() <= tol::LINEAR {
            return Err(GsdWireError::BadValue("two sections at one place"));
        }
        tangents.push(if t.dot(ahead) < 0.0 { -t } else { t });
    }
    let mut points = Vec::with_capacity(3 * (n - 1) + 1);
    let mut knots = vec![0.0; 4];
    let mut s = 0.0;
    for i in 0..n - 1 {
        let (p, q) = (stations[i].0, stations[i + 1].0);
        let l = p.distance(q);
        points.push(p);
        points.push(p + tangents[i] * (l / 3.0));
        points.push(q - tangents[i + 1] * (l / 3.0));
        s += l;
        let m = if i + 1 < n - 1 { 3 } else { 4 };
        knots.extend(std::iter::repeat_n(s, m));
    }
    points.push(stations[n - 1].0);
    let c =
        BsplineCurve::new(3, knots, points, None).map_err(|e| GsdWireError::Fit(e.to_string()))?;
    let dom = c.domain();
    Ok((Curve::Bspline(Arc::new(c)), dom))
}

// ---------------------------------------------------------------------
// Isoparametric curve

/// The curve of face `face` through the point of the face nearest `at`
/// along which the second parameter stays constant (`along_v`: the first),
/// the parts on the face. A whole period gives a closed curve.
pub fn isoparametric(
    solid: &Solid,
    face: FaceId,
    at: DVec3,
    along_v: bool,
) -> Result<Vec<Piece>, GsdWireError> {
    let f = solid.faces.get(face).ok_or(GsdWireError::Empty)?;
    if !at.is_finite() {
        return Err(GsdWireError::BadValue("point"));
    }
    let chart = FaceChart::new(&solid.vertices, &solid.edges, f)
        .map_err(|e| GsdWireError::Fit(e.to_string()))?;
    let s = chart.surface.clone();
    let mut uv0 = s.project(at);
    // The chart's period shift that holds the point.
    let dom = s.domain();
    for (k, period) in [(0usize, dom.u_period), (1, dom.v_period)] {
        if let Some(p) = period {
            let (lo, hi) = if k == 0 {
                (chart.lo.x, chart.hi.x)
            } else {
                (chart.lo.y, chart.hi.y)
            };
            let x = if k == 0 { &mut uv0.x } else { &mut uv0.y };
            while *x < lo - tol::PARAM {
                *x += p;
            }
            while *x > hi + tol::PARAM {
                *x -= p;
            }
        }
    }
    let (a, b, period) = if along_v {
        (chart.lo.y, chart.hi.y, dom.v_period)
    } else {
        (chart.lo.x, chart.hi.x, dom.u_period)
    };
    if b - a <= tol::PARAM {
        return Err(GsdWireError::NoResult);
    }
    let point = |t: f64| {
        if along_v {
            DVec2::new(uv0.x, t)
        } else {
            DVec2::new(t, uv0.y)
        }
    };
    let closed = period.is_some_and(|p| (b - a - p).abs() <= 1e-9);
    let foot = |t: f64| Some(s.eval(point(t)));
    let piece = kw::fit(&foot, a, b, closed)?;
    let side = |x: DVec3| match chart.contains(x) {
        Where::In => Side::In,
        Where::On | Where::Near => Side::On,
        Where::Out => Side::Out,
    };
    let out: Vec<Piece> = kw::runs(&piece.0, piece.1[0], piece.1[1], &side)
        .into_iter()
        .map(|r| (piece.0.clone(), r))
        .collect();
    if out.is_empty() {
        return Err(GsdWireError::NoResult);
    }
    Ok(out)
}

// ---------------------------------------------------------------------
// Spiral

/// A planar Archimedean spiral: from `start_radius` at `start_angle`
/// (radians from the plane's `x`) to `end_radius` after turning `sweep`
/// radians, about the plane's normal (clockwise: the other way).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiralSpec {
    /// Its origin is the centre.
    pub plane: Plane,
    pub start_radius: f64,
    pub end_radius: f64,
    pub sweep: f64,
    pub start_angle: f64,
    pub clockwise: bool,
}

impl SpiralSpec {
    pub fn validate(&self) -> Result<(), GsdWireError> {
        let finite = [
            self.start_radius,
            self.end_radius,
            self.sweep,
            self.start_angle,
        ]
        .iter()
        .all(|x| x.is_finite());
        if !finite {
            return Err(GsdWireError::BadValue("not finite"));
        }
        if self.start_radius < 0.0 || self.end_radius < 0.0 {
            return Err(GsdWireError::BadValue("negative radius"));
        }
        if self.sweep <= tol::PARAM || self.sweep > 1000.0 * TAU {
            return Err(GsdWireError::BadValue("angle"));
        }
        if (self.end_radius - self.start_radius).abs() <= tol::LINEAR {
            // A constant radius runs round on itself.
            return Err(GsdWireError::BadValue("radii"));
        }
        Ok(())
    }

    /// The point at turn `phi` in `[0, sweep]`.
    pub fn at(&self, phi: f64) -> DVec3 {
        let r = self.start_radius + (self.end_radius - self.start_radius) * phi / self.sweep;
        let a = if self.clockwise {
            self.start_angle - phi
        } else {
            self.start_angle + phi
        };
        let (x, y) = (self.plane.x, self.plane.y);
        self.plane.origin + (x * a.cos() + y * a.sin()) * r
    }
}

/// The spiral of `spec`, fitted (radius linear in the angle).
pub fn spiral(spec: &SpiralSpec) -> Result<Piece, GsdWireError> {
    spec.validate()?;
    let foot = |phi: f64| Some(spec.at(phi));
    Ok(kw::fit(&foot, 0.0, spec.sweep, false)?)
}

// ---------------------------------------------------------------------
// Extremum

/// What an extremum is searched on.
#[derive(Default)]
pub struct Elements<'a> {
    pub curves: Vec<Piece>,
    pub faces: Vec<(&'a Solid, FaceId)>,
    pub points: Vec<DVec3>,
}

/// One direction of an extremum: the unit direction, maximum or minimum.
pub type Extreme = (DVec3, bool);

/// The scores of a point: along each direction, larger is better.
fn score(p: DVec3, dirs: &[Extreme]) -> [f64; 3] {
    let mut s = [0.0; 3];
    for (k, (d, max)) in dirs.iter().enumerate() {
        let v = p.dot(*d);
        s[k] = if *max { v } else { -v };
    }
    s
}

/// The best points of a curve for the first direction: its ends and the
/// local maxima of the score, refined.
fn curve_candidates(c: &Curve, a: f64, b: f64, dirs: &[Extreme], out: &mut Vec<DVec3>) {
    let f = |t: f64| score(c.eval(t), dirs)[0];
    let n = 64;
    let ts: Vec<f64> = (0..=n).map(|k| a + (b - a) * k as f64 / n as f64).collect();
    let vs: Vec<f64> = ts.iter().map(|&t| f(t)).collect();
    out.push(c.eval(a));
    out.push(c.eval(b));
    for k in 0..=n {
        let left = if k > 0 { vs[k - 1] } else { f64::NEG_INFINITY };
        let right = if k < n { vs[k + 1] } else { f64::NEG_INFINITY };
        if vs[k] >= left && vs[k] >= right {
            let (x, y) = (ts[k.saturating_sub(1)], ts[(k + 1).min(n)]);
            let (t, _) = crate::intersect::poly::golden_min(|t| -f(t), x, y, 80);
            out.push(c.eval(t));
            // A flat stretch: its samples are candidates too.
            out.push(c.eval(ts[k]));
        }
    }
}

/// The best points of a face for the first direction: its vertices, its
/// edges' candidates and the interior maxima, refined by Newton steps.
fn face_candidates(solid: &Solid, f: FaceId, dirs: &[Extreme], out: &mut Vec<DVec3>) {
    let face = &solid.faces[f];
    for lp in &face.loops {
        for ce in lp {
            let e = &solid.edges[ce.edge];
            curve_candidates(&e.curve, e.t0, e.t1, dirs, out);
        }
    }
    let Ok(chart) = FaceChart::new(&solid.vertices, &solid.edges, face) else {
        return;
    };
    let s = &chart.surface;
    let (d, sign) = (dirs[0].0, if dirs[0].1 { 1.0 } else { -1.0 });
    let n = 24;
    let at = |i: usize, j: usize| {
        DVec2::new(
            chart.lo.x + (chart.hi.x - chart.lo.x) * i as f64 / n as f64,
            chart.lo.y + (chart.hi.y - chart.lo.y) * j as f64 / n as f64,
        )
    };
    let val = |uv: DVec2| sign * s.eval(uv).dot(d);
    for i in 0..=n {
        for j in 0..=n {
            let uv = at(i, j);
            if !chart.inside_uv(uv) {
                continue;
            }
            let v = val(uv);
            let higher = [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(di, dj)| {
                    let (x, y) = (i as i64 + di, j as i64 + dj);
                    (0..=n as i64).contains(&x)
                        && (0..=n as i64).contains(&y)
                        && val(at(x as usize, y as usize)) > v
                });
            if higher {
                continue;
            }
            out.push(s.eval(uv));
            // Newton on the gradient of the score.
            let mut q = uv;
            for _ in 0..30 {
                let [su, sv] = s.d1(q);
                let [suu, suv, svv] = s.d2(q);
                let g = DVec2::new(su.dot(d), sv.dot(d)) * sign;
                let (a, b, c) = (suu.dot(d) * sign, suv.dot(d) * sign, svv.dot(d) * sign);
                let det = a * c - b * b;
                if det.abs() <= 1e-18 {
                    break;
                }
                let step = DVec2::new((c * g.x - b * g.y) / det, (a * g.y - b * g.x) / det);
                q -= step;
                if step.length() <= 1e-13 {
                    break;
                }
            }
            if chart.inside_uv(q) && val(q) >= v {
                out.push(s.eval(q));
            }
        }
    }
}

/// The point of the elements extreme along the first direction, ties
/// broken by the second and third (Extremum). Refused when points
/// far apart stay equally extreme (another direction decides).
pub fn extremum(elements: &Elements, dirs: &[Extreme]) -> Result<DVec3, GsdWireError> {
    if dirs.is_empty() || dirs.len() > 3 {
        return Err(GsdWireError::BadValue("directions"));
    }
    let dirs: Vec<Extreme> = dirs
        .iter()
        .map(|(d, m)| unit(*d, "direction").map(|d| (d, *m)))
        .collect::<Result<_, _>>()?;
    let mut cands = elements.points.clone();
    for (c, [a, b]) in &elements.curves {
        curve_candidates(c, *a, *b, &dirs, &mut cands);
    }
    for &(s, f) in &elements.faces {
        if f < s.faces.len() {
            face_candidates(s, f, &dirs, &mut cands);
        }
    }
    if cands.is_empty() {
        return Err(GsdWireError::Empty);
    }
    let tie = 10.0 * tol::LINEAR;
    let mut kept = cands;
    for k in 0..dirs.len() {
        let best = kept
            .iter()
            .map(|p| score(*p, &dirs)[k])
            .fold(f64::NEG_INFINITY, f64::max);
        kept.retain(|p| score(*p, &dirs)[k] >= best - tie);
    }
    let first = kept[0];
    if kept.iter().any(|p| p.distance(first) > 1e3 * tol::LINEAR) {
        return Err(GsdWireError::NotUnique);
    }
    Ok(first)
}

/// What an Extremum Polar looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polar {
    MaxRadius,
    MinRadius,
    MaxAngle,
    MinAngle,
}

/// The point of a planar contour extreme in radius or angle about the
/// origin of `plane` (angles from its `x` axis, counter-clockwise about
/// its normal, in `[0, 2π)`): Extremum Polar.
pub fn extremum_polar(curves: &[Piece], plane: &Plane, kind: Polar) -> Result<DVec3, GsdWireError> {
    if curves.is_empty() {
        return Err(GsdWireError::Empty);
    }
    let n = plane.normal();
    if !n.is_finite() || n.length() <= tol::PARAM {
        return Err(GsdWireError::BadValue("support"));
    }
    let (x, y) = (
        plane.x.normalize(),
        n.normalize().cross(plane.x.normalize()),
    );
    let value = |p: DVec3| {
        let q = p - plane.origin;
        let (u, v) = (q.dot(x), q.dot(y));
        match kind {
            Polar::MaxRadius => u.hypot(v),
            Polar::MinRadius => -u.hypot(v),
            Polar::MaxAngle => v.atan2(u).rem_euclid(TAU),
            Polar::MinAngle => -v.atan2(u).rem_euclid(TAU),
        }
    };
    let mut cands: Vec<(f64, DVec3)> = Vec::new();
    for (c, [a, b]) in curves {
        let f = |t: f64| value(c.eval(t));
        let m = 128;
        let ts: Vec<f64> = (0..=m).map(|k| a + (b - a) * k as f64 / m as f64).collect();
        let vs: Vec<f64> = ts.iter().map(|&t| f(t)).collect();
        for k in 0..=m {
            let left = if k > 0 { vs[k - 1] } else { f64::NEG_INFINITY };
            let right = if k < m { vs[k + 1] } else { f64::NEG_INFINITY };
            if vs[k] >= left && vs[k] >= right {
                let (lo, hi) = (ts[k.saturating_sub(1)], ts[(k + 1).min(m)]);
                let (t, _) = crate::intersect::poly::golden_min(|t| -f(t), lo, hi, 80);
                let p = c.eval(t);
                cands.push((value(p), p));
                cands.push((vs[k], c.eval(ts[k])));
            }
        }
    }
    let best = cands.iter().map(|c| c.0).fold(f64::NEG_INFINITY, f64::max);
    let tie = match kind {
        Polar::MaxRadius | Polar::MinRadius => 10.0 * tol::LINEAR,
        _ => 1e-9,
    };
    let kept: Vec<DVec3> = cands
        .iter()
        .filter(|c| c.0 >= best - tie)
        .map(|c| c.1)
        .collect();
    let first = *kept.first().ok_or(GsdWireError::NoResult)?;
    if kept.iter().any(|p| p.distance(first) > 1e3 * tol::LINEAR) {
        return Err(GsdWireError::NotUnique);
    }
    Ok(first)
}
