// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a sweep or a multi-sections surface does to its paths before it runs
//! along them (docs/design/gsd-depth.md §3, "Relimited and smoothed paths"):
//! a spine kept between two limits, a guide with its corners and jumps of
//! curvature smoothed, a closed section started at any of its points.

use super::track::{root, ArcTable};
use super::{chain, Chain, SurfError};
use crate::curve::Curve;
use crate::gsd_wire::smooth::{smooth, SmoothOptions};
use crate::tol;
use glam::DVec3;
use std::sync::Arc;

/// Steps per curve of a path a plane's crossing is looked for in.
const STEPS: usize = 64;

/// Where a path is to end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathLimit {
    /// The place nearest a point.
    Point(DVec3),
    /// Where the path crosses the plane through `at`.
    Plane { at: DVec3, normal: DVec3 },
}

/// The two limits of a path; none keeps the path's own end.
pub type PathLimits = [Option<PathLimit>; 2];

/// The lengths on a path at which `limit` ends it; a plane may be crossed
/// more than once.
fn places(arc: &ArcTable, limit: &PathLimit) -> Vec<f64> {
    match *limit {
        PathLimit::Point(p) => arc
            .curves
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (t, q) = c.closest(p);
                (q.distance(p), arc.length_to(i, t))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
            .into_iter()
            .collect(),
        PathLimit::Plane { at, normal } => {
            let n = normal.normalize_or_zero();
            let high = |s: f64| (arc.at(s).0 - at).dot(n);
            let count = STEPS * arc.curves.len();
            let s = |k: usize| arc.length() * k as f64 / count as f64;
            let mut out: Vec<f64> = (0..=count)
                .map(s)
                .filter(|&x| high(x).abs() <= tol::LINEAR)
                .collect();
            for k in 0..count {
                let (a, b) = (high(s(k)), high(s(k + 1)));
                if a * b < 0.0 && a.abs() > tol::LINEAR && b.abs() > tol::LINEAR {
                    out.push(root(&high, s(k), s(k + 1)));
                }
            }
            out.sort_by(f64::total_cmp);
            out
        }
    }
}

/// The lengths between which a path is kept: from the first limit on to the
/// second, whichever way round they were given. A closed path needs both.
pub(super) fn kept(
    arc: &ArcTable,
    closed: bool,
    limits: &PathLimits,
) -> Result<[f64; 2], SurfError> {
    if closed && limits.iter().any(Option::is_none) {
        return Err(SurfError::PathLimit);
    }
    let found = limits.map(|l| l.map(|l| places(arc, &l)));
    if found.iter().flatten().any(Vec::is_empty) {
        return Err(SurfError::PathLimit);
    }
    let first = |v: &[f64]| v[0];
    let last = |v: &[f64]| v[v.len() - 1];
    let [lo, hi] = match (&found[0], &found[1]) {
        (None, None) => [0.0, arc.length()],
        (Some(a), None) => [first(a), arc.length()],
        (None, Some(b)) => [0.0, last(b)],
        (Some(a), Some(b)) if first(a) <= last(b) => [first(a), last(b)],
        (Some(a), Some(b)) => [first(b), last(a)],
    };
    if hi - lo <= 1e-6 * arc.length() {
        return Err(SurfError::PathLimit);
    }
    Ok([lo, hi])
}

/// `path` between its limits. A closed path keeps the part from the one to
/// the other along its own direction.
pub fn relimited(path: &Chain, limits: &PathLimits) -> Result<Chain, SurfError> {
    if limits.iter().all(Option::is_none) {
        return Ok(path.clone());
    }
    let arc = ArcTable::new(&path.curves)?;
    let [lo, hi] = kept(&arc, path.closed, limits)?;
    let ([i, j], [ta, tb]) = {
        let (a, b) = (arc.locate(lo), arc.locate(hi));
        ([a.0, b.0], [a.1, b.1])
    };
    let mut curves = Vec::new();
    for (k, c) in path.curves.iter().enumerate().take(j + 1).skip(i) {
        let [a, b] = c.domain();
        let from = if k == i { ta } else { a };
        let to = if k == j { tb } else { b };
        // A limit at a joint leaves nothing of the curve on its far side.
        if to - from <= 1e-9 * (b - a) {
            continue;
        }
        curves.push(if from == a && to == b {
            c.clone()
        } else {
            c.segment(from, to)?
        });
    }
    if curves.is_empty() {
        return Err(SurfError::PathLimit);
    }
    Ok(Chain {
        curves,
        closed: false,
    })
}

/// `path` with its corners and the jumps of its curvature smoothed within
/// `deviation`; 0 leaves it as it is.
pub fn smoothed(path: &Chain, deviation: f64) -> Result<Chain, SurfError> {
    smoothed_to(path, deviation, None)
}

/// [`smoothed`], but corners that turn more than `sharpest` (radians) stay.
pub fn smoothed_to(
    path: &Chain,
    deviation: f64,
    sharpest: Option<f64>,
) -> Result<Chain, SurfError> {
    if deviation == 0.0 {
        return Ok(path.clone());
    }
    let pieces: Vec<_> = (path.curves.iter())
        .map(|c| (Curve::Bspline(Arc::new(c.clone())), c.domain()))
        .collect();
    let options = SmoothOptions {
        deviation,
        curvature: true,
        sharpest,
    };
    let made = smooth(&pieces, &options).map_err(|_| SurfError::Deviation)?;
    if made.places.is_empty() {
        return Ok(path.clone());
    }
    chain(&made.pieces)
}

/// The closed `section` started at its point nearest `p`; an open one as it
/// is.
pub fn started_at(section: &Chain, p: DVec3) -> Result<Chain, SurfError> {
    if !section.closed {
        return Ok(section.clone());
    }
    let (i, t, _) = section
        .curves
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (t, q) = c.closest(p);
            (i, t, q.distance(p))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .ok_or(SurfError::Empty)?;
    let c = &section.curves[i];
    let [a, b] = c.domain();
    let least = 1e-6 * (b - a);
    let n = section.curves.len();
    let turned = |from: usize| (0..n).map(move |k| (from + k) % n);
    // At a joint the curves only change places.
    let joint = if t - a <= least {
        Some(i)
    } else if b - t <= least {
        Some((i + 1) % n)
    } else {
        None
    };
    let curves = match joint {
        Some(from) => turned(from).map(|k| section.curves[k].clone()).collect(),
        None => {
            let (before, after) = (c.segment(a, t)?, c.segment(t, b)?);
            std::iter::once(after)
                .chain(turned(i + 1).take(n - 1).map(|k| section.curves[k].clone()))
                .chain([before])
                .collect()
        }
    };
    Ok(Chain {
        curves,
        closed: true,
    })
}
