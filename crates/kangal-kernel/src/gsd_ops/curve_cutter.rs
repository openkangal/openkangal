// SPDX-License-Identifier: AGPL-3.0-or-later
//! A curve drawn on a sheet as a cutter (docs/design/cutting-tools.md, "Cut
//! along a curve"): a narrow ribbon that stands on the sheet along it. An end
//! inside the sheet is run on, straight over the sheet, to its border.

use super::cut_along::{standing, CutAlongError, On, PLACES, WIDTH, WIDTHS};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve_on_surface::support::{Reach, Support};
use crate::gsd_ops::support_normal;
use crate::gsd_surface::{chain, SurfError};
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;

/// A curve farther from the sheet than this is not on it (mm). Nearer, the
/// cut runs below the curve, square to the sheet.
const OFF: f64 = 0.1;
/// Steps a run-on takes over a length like the sheet's.
const STEPS: f64 = 40.0;
/// A run-on longer than so many times the sheet's size finds no border.
const FARTHEST: f64 = 4.0;

/// The cutter of `sheet` along `pieces`, one run of curves on it. With
/// `run_on` an end inside the sheet goes on to its border; without, such a
/// curve parts nothing and is refused.
pub fn curve_cutter(sheet: &Solid, pieces: &[Piece], run_on: bool) -> Result<Solid, CutAlongError> {
    let mut run = chain(pieces).map_err(|e| match e {
        SurfError::NotChained => CutAlongError::Several,
        _ => CutAlongError::NoRibbon,
    })?;
    let mut off = 0.0f64;
    for c in &run.curves {
        let [a, b] = c.domain();
        for k in 0..=PLACES {
            let at = c.eval(a + (b - a) * k as f64 / PLACES as f64);
            let gap = support_normal(sheet, at).map_or(f64::INFINITY, |x| x.1);
            if gap.is_nan() || gap > OFF {
                return Err(CutAlongError::Off { gap, at });
            }
            off = off.max(gap);
        }
    }
    let length: f64 = run.curves.iter().map(|c| c.length()).sum();
    let wide = (WIDTH * length).clamp(WIDTHS[0], WIDTHS[1]).max(4.0 * off);
    if run.closed {
        return standing(sheet, &run, wide);
    }
    let on = On::new(sheet).ok_or(CutAlongError::NoRibbon)?;
    let ends = [
        (run.start(), -run.curves[0].start_tangent()),
        (run.end(), run.curves[run.curves.len() - 1].end_tangent()),
    ];
    for (k, (p, way)) in ends.into_iter().enumerate() {
        let way = way.normalize_or_zero();
        if !on.holds(p + way * (0.1 * wide)) {
            continue;
        }
        if !run_on {
            return Err(CutAlongError::EndsInside);
        }
        let more = to_border(sheet, p, way, off).ok_or(CutAlongError::EndsInside)?;
        if k == 0 {
            run.curves.insert(0, more.reversed());
        } else {
            run.curves.push(more);
        }
    }
    standing(sheet, &run, wide)
}

/// The straight way over `sheet` from `p` in direction `way` to the border.
fn to_border(sheet: &Solid, p: DVec3, way: DVec3, off: f64) -> Option<BsplineCurve> {
    let support = Support::faces((0..sheet.faces.len()).map(|f| (sheet, f))).ok()?;
    let (mut spot, mut dir) = support.along(p, way, 2.0 * off + 10.0 * tol::LINEAR)?;
    let (lo, hi) = (sheet.edges.iter())
        .flat_map(|e| (0..=8).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0)))
        .fold((p, p), |(lo, hi), q| (lo.min(q), hi.max(q)));
    let step = hi.distance(lo) / STEPS;
    if step.is_nan() || step <= tol::LINEAR {
        return None;
    }
    let start = dir;
    let mut points = vec![p];
    let mut reached = false;
    for _ in 0..(FARTHEST * STEPS) as usize {
        if let Some((next, turned)) = support.walk(spot, dir, Reach::Along(step)) {
            (spot, dir) = (next, turned);
            points.push(spot.point);
            continue;
        }
        // The border lies within this step.
        let (mut low, mut high) = (0.0, step);
        let mut last = None;
        while high - low > 0.1 * tol::LINEAR {
            let half = 0.5 * (low + high);
            match support.walk(spot, dir, Reach::Along(half)) {
                Some(there) => (low, last) = (half, Some(there)),
                None => high = half,
            }
        }
        if let Some((edge, turned)) = last {
            dir = turned;
            // Too short a last step would bend the curve through it.
            if low < 0.2 * step && points.len() > 1 {
                points.pop();
            }
            points.push(edge.point);
        }
        reached = true;
        break;
    }
    if !reached || points.len() < 2 || p.distance(points[points.len() - 1]) <= tol::LINEAR {
        return None;
    }
    let options = Interpolation {
        start_tangent: Some(start),
        end_tangent: Some(dir),
        ..Default::default()
    };
    BsplineCurve::interpolate(&points, &options).ok()
}
