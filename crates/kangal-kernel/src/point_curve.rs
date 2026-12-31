// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve through a list of points (docs/design/table-curve.md): a
//! spline through all of them, a smoother one within a tolerance, or lines;
//! open or closed; cut at the corners, with directions at its ends.

use crate::bspline::{BsplineCurve, BsplineError};
use crate::curve::Curve;
use crate::tol;
use crate::wireframe::{polyline, Piece};
use glam::DVec3;
use std::sync::Arc;

/// How the curve follows the points.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Way {
    #[default]
    Through,
    /// Every point within the tolerance, corners and ends exactly.
    Smoothed(f64),
    Lines,
}

#[derive(Clone, Debug, Default)]
pub struct PointCurve {
    pub way: Way,
    pub closed: bool,
    /// Points (from 0) where the curve has a corner. A point given twice in
    /// a row is one as well.
    pub corners: Vec<usize>,
    /// A corner wherever the lines beside a point turn by more (radians).
    pub corner_angle: Option<f64>,
    /// Directions at the first and the last point of an open curve. They
    /// are taken the way the points run.
    pub ends: [Option<DVec3>; 2],
}

#[derive(Clone, Debug)]
pub struct Made {
    pub pieces: Vec<Piece>,
    /// How far the farthest point lies off.
    pub deviation: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PointCurveError {
    /// Fewer points than such a curve needs.
    TooFew {
        found: usize,
        needed: usize,
    },
    NotFinite,
    /// There is no point of this number (from 0).
    NoSuchCorner(usize),
    Tolerance,
    /// The curve could not be computed between these points (from 0).
    Failed {
        from: usize,
        to: usize,
    },
}

/// A point with its number in the list and whether it is a corner.
#[derive(Clone, Copy)]
struct At {
    p: DVec3,
    number: usize,
    corner: bool,
}

pub fn point_curve(points: &[DVec3], how: &PointCurve) -> Result<Made, PointCurveError> {
    if points.iter().any(|p| !p.is_finite()) {
        return Err(PointCurveError::NotFinite);
    }
    if let Way::Smoothed(t) = how.way {
        if !(t.is_finite() && t > 0.0) {
            return Err(PointCurveError::Tolerance);
        }
    }
    let mut at = distinct(points, how)?;
    let needed = if how.closed { 3 } else { 2 };
    if at.len() < needed {
        return Err(PointCurveError::TooFew {
            found: at.len(),
            needed,
        });
    }
    if how.way == Way::Lines {
        let points: Vec<DVec3> = at.iter().map(|a| a.p).collect();
        let failed = |_| PointCurveError::Failed {
            from: 0,
            to: points.len() - 1,
        };
        let pieces = polyline(&points, &[], how.closed).map_err(failed)?;
        let deviation = 0.0;
        return Ok(Made { pieces, deviation });
    }
    mark_turns(&mut at, how);
    if how.closed {
        match at.iter().position(|a| a.corner) {
            None => return periodic(&at, how.way),
            // The curve begins and ends at the first corner.
            Some(k) => {
                at.rotate_left(k);
                at.push(at[0]);
            }
        }
    }
    let mut cuts = vec![0];
    cuts.extend((1..at.len() - 1).filter(|&k| at[k].corner));
    cuts.push(at.len() - 1);
    let mut out = Made {
        pieces: Vec::new(),
        deviation: 0.0,
    };
    for w in cuts.windows(2) {
        let run = &at[w[0]..=w[1]];
        let open = |end: bool, k: usize| how.ends[k].filter(|_| end && !how.closed);
        let ends = [open(w[0] == 0, 0), open(w[1] == at.len() - 1, 1)];
        let (curve, off) = run_through(run, how.way, ends)?;
        out.deviation = out.deviation.max(off);
        match curve {
            Some(curve) => out.pieces.extend(in_pieces(curve)),
            None => {
                let line = polyline(&[run[0].p, run[1].p], &[], false);
                out.pieces.extend(line.map_err(|_| failed(run))?);
            }
        }
    }
    Ok(out)
}

/// The points without repeats. One given twice in a row is a corner, unless
/// the two are the ends of a closed curve.
fn distinct(points: &[DVec3], how: &PointCurve) -> Result<Vec<At>, PointCurveError> {
    if let Some(&k) = how.corners.iter().find(|&&k| k >= points.len()) {
        return Err(PointCurveError::NoSuchCorner(k));
    }
    let mut out: Vec<At> = Vec::with_capacity(points.len());
    for (number, &p) in points.iter().enumerate() {
        let corner = how.corners.contains(&number);
        match out.last_mut() {
            Some(last) if last.p.distance(p) <= tol::LINEAR => last.corner = true,
            _ => out.push(At { p, number, corner }),
        }
    }
    if how.closed && out.len() > 1 && out[0].p.distance(out[out.len() - 1].p) <= tol::LINEAR {
        let again = out.pop().is_some_and(|a| a.corner);
        out[0].corner |= again;
    }
    Ok(out)
}

fn mark_turns(at: &mut [At], how: &PointCurve) {
    let Some(limit) = how.corner_angle else {
        return;
    };
    let n = at.len();
    let turns: Vec<bool> = (0..n)
        .map(|k| {
            if !how.closed && (k == 0 || k == n - 1) {
                return false;
            }
            let (before, after) = (at[(k + n - 1) % n].p, at[(k + 1) % n].p);
            (at[k].p - before).angle_between(after - at[k].p) > limit
        })
        .collect();
    for (a, turns) in at.iter_mut().zip(turns) {
        a.corner |= turns;
    }
}

fn failed(run: &[At]) -> PointCurveError {
    PointCurveError::Failed {
        from: run[0].number,
        to: run[run.len() - 1].number,
    }
}

type Fitted = Result<(BsplineCurve, f64), BsplineError>;

fn fit(points: &[DVec3], way: Way, closed: bool, ends: [Option<DVec3>; 2]) -> Fitted {
    match way {
        Way::Smoothed(tolerance) => {
            let made = BsplineCurve::smoothed_points(points, closed, ends, tolerance)?;
            Ok((made.curve, made.deviation))
        }
        _ => Ok((BsplineCurve::through_points(points, closed, ends)?, 0.0)),
    }
}

fn periodic(at: &[At], way: Way) -> Result<Made, PointCurveError> {
    let points: Vec<DVec3> = at.iter().map(|a| a.p).collect();
    let (curve, deviation) = fit(&points, way, true, [None; 2]).map_err(|_| failed(at))?;
    let range = curve.domain();
    let pieces = vec![(Curve::Bspline(Arc::new(curve)), range)];
    Ok(Made { pieces, deviation })
}

/// The curve of one run between corners; `None` for a straight one of two
/// points.
fn run_through(
    run: &[At],
    way: Way,
    ends: [Option<DVec3>; 2],
) -> Result<(Option<BsplineCurve>, f64), PointCurveError> {
    let points: Vec<DVec3> = run.iter().map(|a| a.p).collect();
    let n = points.len();
    // A direction is a line's: which way along it the points say.
    let with = |d: Option<DVec3>, chord: DVec3| d.map(|d| if d.dot(chord) < 0.0 { -d } else { d });
    let ends = [
        with(ends[0], points[1] - points[0]),
        with(ends[1], points[n - 1] - points[n - 2]),
    ];
    if n == 2 && ends == [None; 2] {
        return Ok((None, 0.0));
    }
    let (curve, off) = fit(&points, way, false, ends).map_err(|_| failed(run))?;
    Ok((Some(curve), off))
}

/// An open curve as an edge; one that comes back to its start as two, for an
/// edge with both ends in one point would be a closed one.
fn in_pieces(curve: BsplineCurve) -> Vec<Piece> {
    let [a, b] = curve.domain();
    let meets = curve.eval(a).distance(curve.eval(b)) <= tol::LINEAR;
    let curve = Curve::Bspline(Arc::new(curve));
    if meets {
        let middle = 0.5 * (a + b);
        return vec![(curve.clone(), [a, middle]), (curve, [middle, b])];
    }
    vec![(curve, [a, b])]
}
