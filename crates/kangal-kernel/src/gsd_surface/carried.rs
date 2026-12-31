// SPDX-License-Identifier: AGPL-3.0-or-later
//! Any curve of the model extruded or revolved into a sheet
//! (docs/design/surface-options.md §3): edges, boundaries and space curves,
//! where the sketch based builders take the profile of one sketch plane.
//!
//! Lines and arcs in one plane go through the sketch based builders, so their
//! faces are planes, cylinders, cones, spheres and tori. Any other curve
//! gives the exact (rational) B-spline surface: a B-spline moved along a line
//! or round a circle is one.

use super::{grid_sheet, to_bspline};
use crate::body::{extrude_sheet, BodyError};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, BsplineSurface, SECTION_JOIN};
use crate::check::check_sheet;
use crate::curve::Curve;
use crate::geom::Plane;
use crate::profile::{find_paths, Curve2, PathError};
use crate::revolve::{revolve_sheet, RevolveError};
use crate::tol;
use crate::wireframe::Piece;
use glam::{DQuat, DVec2, DVec3};
use std::f64::consts::TAU;

/// The smallest sine between a curve and the way it is carried.
const MIN_SINE: f64 = 1e-6;
/// Samples of a curve where it is tested.
const SAMPLES: usize = 64;

/// Why a curve cannot be extruded or revolved.
#[derive(Clone, Debug, PartialEq)]
pub enum CarryError {
    /// No curve.
    Empty,
    /// Three curves end in one point: curve `piece` is one of them.
    Branch {
        piece: usize,
    },
    /// The curve runs along the extrusion direction, or round the axis, at
    /// some point: the surface would fold there.
    Along {
        piece: usize,
    },
    /// The curves lie in a plane that holds the direction.
    InPlane,
    /// The curve meets the axis, or crosses it.
    MeetsAxis {
        piece: usize,
    },
    /// The lengths or angles give nothing.
    Range,
    /// No direction or no axis.
    Direction,
    Failed(String),
}

impl std::fmt::Display for CarryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CarryError::Empty => write!(f, "there is no curve"),
            CarryError::Branch { piece } => {
                write!(f, "three curves meet at an end of curve {}", piece + 1)
            }
            CarryError::Along { piece } => {
                write!(f, "curve {} runs the way it is carried", piece + 1)
            }
            CarryError::InPlane => write!(f, "the direction lies in the plane of the curves"),
            CarryError::MeetsAxis { piece } => write!(f, "curve {} meets the axis", piece + 1),
            CarryError::Range => write!(f, "the lengths or angles give nothing"),
            CarryError::Direction => write!(f, "the direction has no length"),
            CarryError::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for CarryError {}

fn failed(e: impl std::fmt::Display) -> CarryError {
    CarryError::Failed(e.to_string())
}

/// The sheet the curves sweep along `dir` from `h0` to `h1` (mm along the
/// unit direction), and for every face the curve that swept it. Curves
/// that meet end to end share an edge; several chains give several pieces.
///
/// Passes [`check_sheet`].
pub fn extrude_curves(
    pieces: &[Piece],
    dir: DVec3,
    h0: f64,
    h1: f64,
) -> Result<(Solid, Vec<usize>), CarryError> {
    if pieces.is_empty() {
        return Err(CarryError::Empty);
    }
    let dir = dir.try_normalize().ok_or(CarryError::Direction)?;
    if !(h0.is_finite() && h1.is_finite() && h1 - h0 > tol::LINEAR) {
        return Err(CarryError::Range);
    }
    if let Some(plane) = common_plane(pieces, |along| along.cross(dir).cross(along)) {
        if plane.normal().dot(dir).abs() <= MIN_SINE {
            return Err(CarryError::InPlane);
        }
        if let Some(flat) = flattened(pieces, &plane) {
            let paths = find_paths(&flat, SECTION_JOIN).map_err(branch)?;
            return extrude_sheet(&plane, &paths, dir, h0, h1).map_err(|e| match e {
                BodyError::Empty => CarryError::Empty,
                e => failed(e),
            });
        }
    }
    sheet_of(
        pieces,
        |k, c| {
            if (0..=SAMPLES).any(|i| {
                let t = tangent(c, i);
                t.cross(dir).length() <= MIN_SINE
            }) {
                return Err(CarryError::Along { piece: k });
            }
            let points = (c.points().iter())
                .flat_map(|p| [*p + dir * h0, *p + dir * h1])
                .collect();
            let weights = c
                .weights()
                .map(|w| w.iter().flat_map(|w| [*w, *w]).collect());
            BsplineSurface::new(
                [c.degree(), 1],
                [c.knots().to_vec(), vec![0.0, 0.0, 1.0, 1.0]],
                [c.points().len(), 2],
                points,
                weights,
            )
            .map_err(failed)
        },
        false,
    )
}

/// The sheet the curves sweep about the axis through `origin` along `axis`
/// from the angle `a0` to `a1` (radians, right-handed, 0 where the curves
/// are; at most a whole turn), and for every face the curve that swept it.
/// Lines and arcs in a plane with the axis may touch it at their ends; other
/// curves stay clear of it.
///
/// Passes [`check_sheet`].
pub fn revolve_curves(
    pieces: &[Piece],
    origin: DVec3,
    axis: DVec3,
    a0: f64,
    a1: f64,
) -> Result<(Solid, Vec<usize>), CarryError> {
    if pieces.is_empty() {
        return Err(CarryError::Empty);
    }
    let axis = axis.try_normalize().ok_or(CarryError::Direction)?;
    let turn = a1 - a0;
    if !(a0.is_finite() && a1.is_finite() && turn > 1e-6 && turn <= TAU + 1e-9) {
        return Err(CarryError::Range);
    }
    if let Some((plane, flat)) = meridian(pieces, origin, axis) {
        let paths = find_paths(&flat, SECTION_JOIN).map_err(branch)?;
        let q = DQuat::from_axis_angle(axis, a0);
        let start = Plane {
            origin,
            x: q * plane.x,
            y: q * plane.y,
        };
        match revolve_sheet(&start, &paths, DVec2::ZERO, DVec2::X, turn) {
            Ok(made) => return Ok(made),
            // An arc whose circle reaches the axis while the arc stays clear
            // of it: no torus face here, but a B-spline one.
            Err(RevolveError::SpindleTorus { .. }) => {}
            Err(RevolveError::Empty) => return Err(CarryError::Empty),
            Err(RevolveError::BadAngle) => return Err(CarryError::Range),
            Err(RevolveError::BadAxis) => return Err(CarryError::Direction),
            Err(RevolveError::CrossesAxis { curve } | RevolveError::TouchesAxis { curve }) => {
                return Err(CarryError::MeetsAxis { piece: curve })
            }
            Err(e) => return Err(failed(e)),
        }
    }
    let whole = (turn - TAU).abs() <= 1e-9;
    let arc =
        BsplineCurve::circle_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 1.0, a0, a0 + turn.min(TAU))
            .map_err(failed)?;
    let arc_weights: Vec<f64> = (0..arc.points().len()).map(|i| arc.weight(i)).collect();
    let out = |p: DVec3| (p - origin) - axis * (p - origin).dot(axis);
    sheet_of(
        pieces,
        |k, c| {
            for i in 0..=SAMPLES {
                let [t0, t1] = c.domain();
                let r = out(c.eval(t0 + (t1 - t0) * i as f64 / SAMPLES as f64));
                if r.length() <= 10.0 * tol::LINEAR {
                    return Err(CarryError::MeetsAxis { piece: k });
                }
                if tangent(c, i).cross(axis.cross(r).normalize()).length() <= MIN_SINE {
                    return Err(CarryError::Along { piece: k });
                }
            }
            let mut points = Vec::new();
            let mut weights = Vec::new();
            for (i, p) in c.points().iter().enumerate() {
                let r = out(*p);
                let (centre, y) = (*p - r, axis.cross(r));
                for (q, w) in arc.points().iter().zip(&arc_weights) {
                    points.push(centre + r * q.x + y * q.y);
                    weights.push(c.weight(i) * w);
                }
            }
            BsplineSurface::new(
                [c.degree(), arc.degree()],
                [c.knots().to_vec(), arc.knots().to_vec()],
                [c.points().len(), arc.points().len()],
                points,
                Some(weights),
            )
            .map_err(failed)
        },
        whole,
    )
}

fn tangent(c: &BsplineCurve, i: usize) -> DVec3 {
    let [t0, t1] = c.domain();
    c.d1(t0 + (t1 - t0) * i as f64 / SAMPLES as f64)
        .normalize_or_zero()
}

fn branch(e: PathError) -> CarryError {
    match e {
        PathError::Empty => CarryError::Empty,
        PathError::Branch { curves, .. } => CarryError::Branch {
            piece: curves.first().copied().unwrap_or(0),
        },
    }
}

/// The patches `patch` makes of the curves, chain by chain, as one sheet.
fn sheet_of(
    pieces: &[Piece],
    patch: impl Fn(usize, &BsplineCurve) -> Result<BsplineSurface, CarryError>,
    closed_v: bool,
) -> Result<(Solid, Vec<usize>), CarryError> {
    let mut parts = Vec::new();
    let mut src = Vec::new();
    for run in runs(pieces)? {
        let mut row = Vec::new();
        for &(k, back) in &run.pieces {
            let c = to_bspline(&pieces[k]).map_err(failed)?;
            // A closed curve is opened where it starts: the patches run from
            // end to end, and the sheet closes them.
            let c = if c.is_periodic() {
                let [a, b] = c.domain();
                c.segment(a, b).map_err(failed)?
            } else {
                c
            };
            let c = if back { c.reversed() } else { c };
            row.push(patch(k, &c)?);
        }
        let s = grid_sheet(&[row], run.closed, closed_v).map_err(failed)?;
        // A closed way round is cut in two: one curve on its own along the
        // curve, a whole turn across (row by row).
        let owners: Vec<usize> = if run.closed && run.pieces.len() == 1 {
            vec![run.pieces[0].0; 2]
        } else {
            run.pieces.iter().map(|p| p.0).collect()
        };
        let rows = s.faces.len() / owners.len().max(1);
        for _ in 0..rows {
            src.extend(owners.iter().copied());
        }
        parts.push(s);
    }
    let refs: Vec<&Solid> = parts.iter().collect();
    let s = Solid::side_by_side(&refs);
    check_sheet(&s).map_err(|d| CarryError::Failed(crate::check::said(&d)))?;
    Ok((s, src))
}

/// Curves end to end: which, and whether each runs backwards.
struct Run {
    pieces: Vec<(usize, bool)>,
    closed: bool,
}

/// The curves in chains; a point where three end is refused.
fn runs(pieces: &[Piece]) -> Result<Vec<Run>, CarryError> {
    let ends: Vec<[DVec3; 2]> = pieces
        .iter()
        .map(|(c, [a, b])| [c.eval(*a), c.eval(*b)])
        .collect();
    let whole = |k: usize| ends[k][0].distance(ends[k][1]) <= SECTION_JOIN;
    // The ends of other curves at `p`.
    let at = |p: DVec3, but: (usize, usize)| -> Vec<(usize, usize)> {
        (0..pieces.len())
            .filter(|&k| !whole(k))
            .flat_map(|k| [(k, 0), (k, 1)])
            .filter(|&e| e != but && ends[e.0][e.1].distance(p) <= SECTION_JOIN)
            .collect()
    };
    for (k, e) in ends.iter().enumerate() {
        if (0..2).any(|i| !whole(k) && at(e[i], (k, i)).len() > 1) {
            return Err(CarryError::Branch { piece: k });
        }
    }
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for first in 0..pieces.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut run = std::collections::VecDeque::from([(first, false)]);
        let mut closed = whole(first);
        if !closed {
            for forward in [true, false] {
                let mut end = (first, usize::from(forward));
                while let Some(&(k, i)) = at(ends[end.0][end.1], end).first() {
                    if used[k] {
                        closed = true;
                        break;
                    }
                    used[k] = true;
                    if forward {
                        run.push_back((k, i == 1));
                    } else {
                        run.push_front((k, i == 0));
                    }
                    end = (k, 1 - i);
                }
                if closed {
                    break;
                }
            }
        }
        out.push(Run {
            pieces: run.into(),
            closed,
        });
    }
    Ok(out)
}

/// Points that tell where a line or arc lies; `None` for another curve.
fn frame_points(pieces: &[Piece]) -> Option<Vec<DVec3>> {
    let mut out = Vec::new();
    for (c, [a, b]) in pieces {
        match c {
            Curve::Line(_) => out.extend([c.eval(*a), c.eval(*b)]),
            Curve::Circle(x) => out.extend([
                x.center,
                x.center + x.x * x.radius,
                x.center + x.y * x.radius,
            ]),
            _ => return None,
        }
    }
    Some(out)
}

/// The plane the lines and arcs lie in; lines on one carrier take the plane
/// with the normal `free` gives for their direction.
fn common_plane(pieces: &[Piece], free: impl Fn(DVec3) -> DVec3) -> Option<Plane> {
    let points = frame_points(pieces)?;
    let origin = points[0];
    let far = |f: &dyn Fn(DVec3) -> f64| {
        points
            .iter()
            .copied()
            .max_by(|p, q| f(*p).total_cmp(&f(*q)))
    };
    let x = (far(&|p| p.distance(origin))? - origin).try_normalize()?;
    let across = |p: DVec3| (p - origin) - x * (p - origin).dot(x);
    let y = across(far(&|p| across(p).length())?);
    let normal = if y.length() <= tol::LINEAR {
        free(x).try_normalize()?
    } else {
        x.cross(y).try_normalize()?
    };
    points
        .iter()
        .all(|p| (*p - origin).dot(normal).abs() <= tol::LINEAR)
        .then(|| Plane {
            origin,
            x,
            y: normal.cross(x),
        })
}

/// The plane through the axis (`x` along it) that holds the lines and arcs,
/// with them in it.
fn meridian(pieces: &[Piece], origin: DVec3, axis: DVec3) -> Option<(Plane, Vec<Curve2>)> {
    let points = frame_points(pieces)?;
    let out = |p: DVec3| (p - origin) - axis * (p - origin).dot(axis);
    let far = points
        .iter()
        .copied()
        .max_by(|p, q| out(*p).length().total_cmp(&out(*q).length()))?;
    let y = out(far).try_normalize()?;
    let plane = Plane { origin, x: axis, y };
    let n = plane.normal();
    if points
        .iter()
        .any(|p| (*p - origin).dot(n).abs() > tol::LINEAR)
    {
        return None;
    }
    flattened(pieces, &plane).map(|flat| (plane, flat))
}

/// Lines and arcs in the coordinates of the plane they lie in.
fn flattened(pieces: &[Piece], plane: &Plane) -> Option<Vec<Curve2>> {
    pieces
        .iter()
        .map(|(c, [a, b])| match c {
            Curve::Line(_) => Some(Curve2::Line {
                a: plane.project(c.eval(*a)),
                b: plane.project(c.eval(*b)),
            }),
            Curve::Circle(x) => {
                let center = plane.project(x.center);
                if (b - a).abs() >= TAU - 1e-9 {
                    return Some(Curve2::Circle {
                        center,
                        radius: x.radius,
                    });
                }
                let (p, q) = (plane.project(c.eval(*a)), plane.project(c.eval(*b)));
                let same = (x.normal().dot(plane.normal()) > 0.0) == (b > a);
                let (start, end) = if same { (p, q) } else { (q, p) };
                Some(Curve2::Arc { center, start, end })
            }
            _ => None,
        })
        .collect()
}
