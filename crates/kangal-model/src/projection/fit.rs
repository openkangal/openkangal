// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sketch spline that follows a curve given by its points only
//! (docs/design/sketch-projection.md, "Free edges"): the intersection curves
//! of a solid have no closed form, so the element is a spline through points
//! of the curve, as many as it takes to stay within the tolerance.

use crate::curve_offset::{FreeCurve, TOLERANCE};
use crate::sketch::SketchEntity;
use glam::DVec2;

/// Points of the first try, on an open and a closed curve alike.
const FIRST: usize = 9;
/// The most points a fitted spline may have.
const MOST: usize = 240;
/// Smaller than this (mm), a curve is no sketch element.
const SPECK: f64 = 1.0e-6;

/// The spline through points of `at` over `t0..t1` (`closed`: a whole loop).
pub(super) fn spline(
    at: &dyn Fn(f64) -> DVec2,
    [t0, t1]: [f64; 2],
    closed: bool,
) -> Result<SketchEntity, &'static str> {
    let mut ts: Vec<f64> = (0..FIRST)
        .map(|k| t0 + (t1 - t0) * k as f64 / (FIRST - 1) as f64)
        .collect();
    if ts.iter().all(|t| at(*t).distance(at(t0)) <= SPECK) {
        return Err("err_p3d_curve");
    }
    if let Some(line) = straight(at, [t0, t1], closed) {
        return Ok(line);
    }
    loop {
        let mut points: Vec<DVec2> = ts.iter().map(|t| at(*t)).collect();
        if closed {
            points.pop();
        }
        let made = SketchEntity::Spline {
            points,
            closed,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        };
        let fit = FreeCurve::of(&made).ok_or("err_p3d_curve")?;
        let strays = |a: f64, b: f64| {
            [0.25, 0.5, 0.75].iter().any(|f| {
                let q = at(a + (b - a) * f);
                fit.point(fit.project(q)).distance(q) > TOLERANCE
            })
        };
        let extra: Vec<f64> = ts
            .windows(2)
            .filter(|w| strays(w[0], w[1]))
            .map(|w| 0.5 * (w[0] + w[1]))
            .collect();
        if extra.is_empty() {
            return Ok(made);
        }
        if ts.len() + extra.len() > MOST {
            return Err("err_p3d_curve");
        }
        ts.extend(extra);
        ts.sort_by(f64::total_cmp);
    }
}

/// The curve as a line, when all of it lies on one (a plane curve seen
/// edge-on): over everything it covers.
fn straight(at: &dyn Fn(f64) -> DVec2, [t0, t1]: [f64; 2], closed: bool) -> Option<SketchEntity> {
    let points: Vec<DVec2> = (0..=256)
        .map(|k| at(t0 + (t1 - t0) * k as f64 / 256.0))
        .collect();
    let farthest = |from: DVec2| {
        points
            .iter()
            .copied()
            .max_by(|p, q| p.distance(from).total_cmp(&q.distance(from)))
            .unwrap_or(from)
    };
    let a = farthest(points[0]);
    let b = farthest(a);
    let along = (b - a).try_normalize()?;
    if points
        .iter()
        .any(|p| along.perp_dot(*p - a).abs() > TOLERANCE * 1.0e-3)
    {
        return None;
    }
    // An open curve that does not turn back keeps its own ends.
    let ends = [points[0], points[points.len() - 1]];
    if !closed && (ends[0].distance(ends[1]) - a.distance(b)).abs() <= SPECK {
        return Some(SketchEntity::Line {
            a: ends[0],
            b: ends[1],
        });
    }
    Some(SketchEntity::Line { a, b })
}
