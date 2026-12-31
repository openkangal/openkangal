// SPDX-License-Identifier: AGPL-3.0-or-later
//! Projections that fall beside the faces: by no more than a projected curve
//! may stray, they lie on the border; by more, how far is said.

use super::{fit, runs, Patch, Piece, Side, WireError, FIT_TOL, SAMPLES};
use crate::curve::{Curve, Line};
use crate::intersect;
use glam::DVec3;

/// The place of the border nearest to a foot beside a face.
struct Miss {
    border: DVec3,
    by: f64,
}

/// How far the foot of `p` misses the faces: the least of all.
fn miss(ps: &[Patch], p: DVec3, dir: Option<DVec3>) -> Option<Miss> {
    let feet = |patch: &Patch| -> Vec<DVec3> {
        let Some(dir) = dir else {
            return vec![patch.surface.closest(p).1];
        };
        let line = Curve::Line(Line { origin: p, dir });
        let hits = intersect::curve_surface(&line, &patch.surface);
        hits.map_or(Vec::new(), |h| h.hits.iter().map(|h| h.point).collect())
    };
    let to_border = |patch: &Patch, foot: DVec3| {
        let at = |(c, [t0, t1]): &Piece| c.eval(c.project_in(foot, *t0, *t1));
        let all = patch.edges.iter().map(at).map(|border| Miss {
            border,
            by: border.distance(foot),
        });
        all.min_by(|a, b| a.by.total_cmp(&b.by))
    };
    let all = ps.iter().flat_map(|patch| {
        let found = feet(patch).into_iter().filter(|q| q.is_finite());
        let found: Vec<Miss> = found.filter_map(|q| to_border(patch, q)).collect();
        found
    });
    all.min_by(|a, b| a.by.total_cmp(&b.by))
}

/// The place of the border `p` falls on within the tolerance.
pub(super) fn on_border(ps: &[Patch], p: DVec3, dir: Option<DVec3>) -> Option<DVec3> {
    let near = miss(ps, p, dir)?;
    (near.by <= 2.0 * FIT_TOL).then_some(near.border)
}

/// The projection of a curve of which nothing falls on a face: along the
/// border, when it runs there. A contour is drawn from border to border, and a
/// fitted curve on the border lies beside it as often as not.
pub(super) fn along_border(
    (curve, [t0, t1]): &Piece,
    ps: &[Patch],
    dir: Option<DVec3>,
) -> Result<Vec<Piece>, WireError> {
    let side = |x: DVec3| match on_border(ps, x, dir) {
        Some(_) => Side::In,
        None => Side::Out,
    };
    let foot = |t: f64| on_border(ps, curve.eval(t), dir);
    let stretches = runs(curve, *t0, *t1, &side);
    let made = stretches.into_iter().map(|[a, b]| fit(&foot, a, b, false));
    let made: Vec<Piece> = made.collect::<Result<_, _>>()?;
    if !made.is_empty() {
        return Ok(made);
    }
    let at = |k: usize| curve.eval(t0 + (t1 - t0) * k as f64 / SAMPLES as f64);
    let least = (0..=SAMPLES).filter_map(|k| miss(ps, at(k), dir));
    match least.map(|m| m.by).min_by(f64::total_cmp) {
        Some(by) => Err(WireError::Beside { by }),
        None => Err(WireError::NoResult),
    }
}
