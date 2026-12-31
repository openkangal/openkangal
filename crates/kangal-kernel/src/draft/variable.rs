// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft with an angle that varies along the neutral line
//! (docs/design/draft_angle.md §1.6): a flat wall becomes a ruled surface
//! through its neutral line whose rulings lean by the angle given there.
//! Between two places the angle changes smoothly, without a slope at the
//! places.

use super::{DraftError, DraftSpec};
use crate::brep::{FaceId, Solid};
use crate::bspline::{BsplineSurface, FitTarget, KnotSpace, OFFSET_DEGREE, OFFSET_TOLERANCE};
use crate::fillet::{LawKind, RadiusLaw};
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// How far from a wall's neutral line a place may lie and still belong to it.
const ON_LINE: f64 = 1e-3;
/// The law interpolates positive values: angles are kept above zero by this.
const LIFT: f64 = 2.0;
/// Spans along the neutral line to begin the fit with.
const SPANS: usize = 8;

/// Whether `at` lies on the neutral line of a flat face to draft.
pub(super) fn on_a_line(solid: &Solid, spec: &DraftSpec, at: DVec3) -> bool {
    let off = |p: &Plane| (at - p.origin).dot(p.normal().normalize()).abs() <= ON_LINE;
    let flat = spec.faces.iter().filter_map(|&f| solid.faces[f].plane());
    off(&spec.neutral) && flat.into_iter().any(|p| off(&p))
}

/// Face `f` drafted by the angles `points` give along its neutral line, and
/// `angle` where the wall ends without one; `None` when no place lies on it
/// (or it is not flat): it takes the one angle.
pub(super) fn drafted(
    solid: &Solid,
    f: FaceId,
    angle: f64,
    points: &[(DVec3, f64)],
    neutral: &Plane,
    pull: DVec3,
) -> Result<Option<Surface>, DraftError> {
    let Some(p) = solid.faces[f].plane() else {
        return Ok(None);
    };
    let (n, m) = (p.normal().normalize(), neutral.normal().normalize());
    let Some(u) = n.cross(m).try_normalize() else {
        return Ok(None);
    };
    // The point of the neutral line nearest the plane's origin.
    let up = (m - n * m.dot(n)).normalize();
    let o = p.origin + up * ((neutral.origin - p.origin).dot(m) / up.dot(m));
    let mut along = [f64::INFINITY, f64::NEG_INFINITY];
    let mut across = [f64::INFINITY, f64::NEG_INFINITY];
    for ce in solid.faces[f].loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        for k in 0..=4 {
            let d = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0) - o;
            let (s, h) = (d.dot(u), d.dot(up));
            along = [along[0].min(s), along[1].max(s)];
            across = [across[0].min(h), across[1].max(h)];
        }
    }
    let [from, to] = along;
    let mut angles: Vec<(f64, f64)> = points
        .iter()
        .filter(|(q, _)| {
            let d = *q - o;
            let s = d.dot(u);
            (d - u * s).length() <= ON_LINE && s >= from - ON_LINE && s <= to + ON_LINE
        })
        .map(|(q, a)| ((*q - o).dot(u).clamp(from, to), a + LIFT))
        .collect();
    if angles.is_empty() {
        return Ok(None);
    }
    for end in along {
        if !angles.iter().any(|x| (x.0 - end).abs() <= ON_LINE) {
            angles.push((end, angle + LIFT));
        }
    }
    let odd = DraftError::UnsupportedSurface {
        face: f,
        what: "the angles along its neutral line do not make a smooth surface",
    };
    let law = RadiusLaw::new(&angles, LawKind::Cubic, None).ok_or(odd.clone())?;
    // The part of the pulling direction square to the line; a wall leaning
    // by the angle has the normal `lean`.
    let square = pull - u * pull.dot(u);
    let reach = square.length();
    let steepest = angles.iter().map(|x| (x.1 - LIFT).sin().abs());
    if reach <= tol::ANGULAR || steepest.fold(0.0, f64::max) >= reach {
        return Err(DraftError::Unreachable { face: f });
    }
    let (a, b) = (square / reach, u.cross(square / reach));
    let side = if n.dot(b) < 0.0 { -1.0 } else { 1.0 };
    let lean = |s: f64| {
        let k = (law.radius(s.clamp(from, to)) - LIFT).sin() / reach;
        a * k + b * (side * (1.0 - k * k).sqrt())
    };
    // The surface's normal is `u x ruling`; it looks as the face's own does.
    let sigma = if solid.faces[f].reversed { -1.0 } else { 1.0 };
    let ruling = |s: f64| (lean(s) * sigma).cross(u);
    let flip = ruling(0.5 * (from + to)).dot(up).signum();
    let room = 0.25 * (to - from) + 1.0;
    let high = 0.25 * (across[1] - across[0]) + 1.0;
    let heights = [across[0] - high, across[1] + high].map(|h| h * flip);
    let point = |uv: DVec2| o + u * uv.x + ruling(uv.x) * uv.y;
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let space = |degree, [a, b]: [f64; 2], spans| {
        KnotSpace::uniform(degree, a.min(b), a.max(b), spans, false).map_err(|_| odd.clone())
    };
    let su = space(OFFSET_DEGREE, [from - room, to + room], SPANS)?;
    let sv = space(1, heights, 1)?;
    let fit = BsplineSurface::approximate(&target, su, sv, OFFSET_TOLERANCE);
    let fit = fit.map_err(|_| odd.clone())?;
    Ok(Some(Surface::Bspline(Arc::new(fit.surface))))
}
