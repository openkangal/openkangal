// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tangency at the end of a spline that has a leg there: a handle, or the
//! first or last leg of its control polygon (docs/design/sketch-options.md).

use super::curve_cache::CurveCache;
use super::model::Model;
use crate::sketch::{ConstraintKind, Part, Ref, Sketch};
use crate::spline::{is_spline_end, leg};
use glam::DVec2;
use kangal_solve::{Kind, Numeric, Point};
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

/// The equation that keeps the leg along the other curve; `None` when no end
/// has a leg (the spline then takes the direction after the solve).
pub(super) fn spline_end(m: &mut Model, sketch: &Sketch, kind: &ConstraintKind) -> Option<Kind> {
    let (a, b) = match kind {
        ConstraintKind::Tangent { a, b, .. } => (a, b),
        ConstraintKind::SameCurvature { end, other } => (end, other),
        _ => return None,
    };
    let points = |r: &Ref| -> Option<(Point, Point)> {
        let [from, to] = leg(sketch, r)?;
        Some((m.point(&from)?, m.point(&to)?))
    };
    let (end, other, own) = match (points(a), points(b)) {
        (Some(own), _) => (a, b, own),
        (None, Some(own)) => (b, a, own),
        (None, None) => return None,
    };
    let at = sketch.point(end)?;
    // Which end of the other curve is at the joint.
    let joint = if is_spline_end(sketch, other) {
        other.part
    } else {
        [Part::Start, Part::End].into_iter().min_by(|x, y| {
            let far = |part: &Part| {
                let r = Ref {
                    geom: other.geom,
                    part: *part,
                };
                sketch.point(&r).map_or(f64::MAX, |q| q.distance(at))
            };
            far(x).total_cmp(&far(y))
        })?
    };
    // The spline continues the other curve: it runs along it where one
    // starts and the other ends, against it otherwise.
    let along = if end.part == joint { PI } else { 0.0 };
    let equation = |(a1, b1): (Point, Point), angle: f64| Kind::Angle {
        a1,
        b1,
        a2: own.0,
        b2: own.1,
        angle,
    };
    if let Some(line) = m.line(other).or_else(|| points(other)) {
        return Some(equation(line, along));
    }
    if let Some((centre, start, end)) = m.arc(other) {
        // An arc runs counter-clockwise, a quarter turn from its radius.
        let radius = (centre, if joint == Part::Start { start } else { end });
        let turn = if along == 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        return Some(equation(radius, turn));
    }
    along_free_end(m, other, joint, along != 0.0, own)
}

/// The leg `own` along (or `against`) the direction an elliptic arc, or a
/// spline without a leg there, has at its end.
fn along_free_end(
    m: &Model,
    other: &Ref,
    joint: Part,
    against: bool,
    own: (Point, Point),
) -> Option<Kind> {
    let id = other.element()?;
    let template = m.free.iter().find(|f| f.0 == id)?.1.clone();
    let mut params = m.unknowns(id)?.to_vec();
    let count = params.len();
    params.extend([own.0 .0, own.0 .1, own.1 .0, own.1 .1]);
    let cache = CurveCache::new(template);
    let sign = if against { -1.0 } else { 1.0 };
    let f = move |v: &[f64]| {
        let Some(curve) = cache.get(&v[..count]) else {
            return 0.0;
        };
        let [a, b] = curve.domain();
        let there = curve.tangent(if joint == Part::Start { a } else { b }) * sign;
        let o = &v[count..];
        let leg = DVec2::new(o[2] - o[0], o[3] - o[1]).normalize_or_zero();
        // The angle between them, so that the opposite way is no solution.
        there.perp_dot(leg).atan2(there.dot(leg))
    };
    Some(Kind::Numeric {
        params,
        f: Numeric(Arc::new(f)),
    })
}
