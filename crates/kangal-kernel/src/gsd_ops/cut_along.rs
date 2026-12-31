// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet cut along a curve that lies on it
//! (docs/design/gsd-offset-extrapolate-blend.md §6): what a blend or a fillet
//! between surfaces takes off its supports.
//!
//! The cutter is a narrow ribbon standing on the sheet along the curve, so
//! that it crosses the sheet at a right angle and nowhere else. An open curve
//! must run from border to border; the ribbon goes on a little past its ends.

use super::blend::support_normal;
use super::fit_curve::fit_between;
use super::FIT;
use crate::boolean::chart::{FaceChart, Where};
use crate::boolean::split::{split, Keep, SplitError};
use crate::brep::{FaceId, Solid};
use crate::bspline::{coons, BsplineCurve, BsplineSurface};
use crate::gsd_surface::{grid_sheet, Chain};
use crate::tol;
use glam::DVec3;

/// The ribbon's half width as a share of the curve's length, and its bounds.
pub(super) const WIDTH: f64 = 0.01;
pub(super) const WIDTHS: [f64; 2] = [0.01, 1.0];
/// Places the sheet's normal is taken at along a curve.
pub(super) const PLACES: usize = 33;

/// Why a sheet is not cut along a curve.
#[derive(Clone, Debug, PartialEq)]
pub enum CutAlongError {
    /// The curve ends inside the sheet: it does not part it in two.
    EndsInside,
    /// No ribbon stands on the sheet along the curve (a fold or a corner of
    /// the sheet runs through it).
    NoRibbon,
    /// The curves do not make one run.
    Several,
    /// The curve is `gap` mm off the sheet at `at`.
    Off {
        gap: f64,
        at: DVec3,
    },
    Split(SplitError),
}

impl std::fmt::Display for CutAlongError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CutAlongError::EndsInside => {
                write!(f, "the curve ends inside the surface and does not part it")
            }
            CutAlongError::NoRibbon => write!(f, "the surface has a corner along the curve"),
            CutAlongError::Several => write!(f, "the curves do not make one run"),
            CutAlongError::Off { gap, .. } => write!(f, "the curve is {gap:.4} mm off the surface"),
            CutAlongError::Split(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CutAlongError {}

/// `sheet` without its part beside `curve` on the side `towards` points to at
/// a point of the curve, and the face of `sheet` each face left comes from.
/// `None` when the sheet has nothing on that side (the curve is its border).
pub(crate) fn cut_along_from(
    sheet: &Solid,
    curve: &Chain,
    towards: &dyn Fn(DVec3) -> DVec3,
) -> Result<Option<(Solid, Vec<FaceId>)>, CutAlongError> {
    let length: f64 = curve.curves.iter().map(|c| c.length()).sum();
    let wide = (WIDTH * length).clamp(WIDTHS[0], WIDTHS[1]);
    let on = On::new(sheet).ok_or(CutAlongError::NoRibbon)?;
    let beside = |p: DVec3| on.holds(p + towards(p) * (0.1 * wide));
    let places: Vec<DVec3> = (curve.curves.iter())
        .flat_map(|c| {
            let [a, b] = c.domain();
            (0..PLACES).map(move |k| c.eval(a + (b - a) * (k as f64 + 0.5) / PLACES as f64))
        })
        .collect();
    if !places.iter().any(|&p| beside(p)) {
        return Ok(None);
    }
    let curves = &curve.curves;
    let ends = !curve.closed;
    if ends {
        let out = |p: DVec3, d: DVec3| !on.holds(p + d.normalize_or_zero() * (0.1 * wide));
        let last = &curves[curves.len() - 1];
        if !(out(curve.start(), -curves[0].start_tangent()) && out(curve.end(), last.end_tangent()))
        {
            return Err(CutAlongError::EndsInside);
        }
    }
    let cutter = standing(sheet, curve, wide)?;
    let middle = places[places.len() / 2];
    let (front, ..) = support_normal(&cutter, middle).ok_or(CutAlongError::NoRibbon)?;
    let keep = if front.dot(towards(middle)) > 0.0 {
        Keep::Back
    } else {
        Keep::Front
    };
    let cut = split(sheet, &cutter, keep).map_err(CutAlongError::Split)?;
    let from = cut.history.faces.iter().map(|f| f.source.face).collect();
    Ok(Some((cut.body, from)))
}

/// The ribbon `wide` to each side of the sheet along all of `curve`; an open
/// one goes on a little past its ends. Its front is the side that lies to the
/// left of the curve, or to the right, all along.
pub(super) fn standing(sheet: &Solid, curve: &Chain, wide: f64) -> Result<Solid, CutAlongError> {
    let (curves, ends) = (&curve.curves, !curve.closed);
    let past = |more: bool| if more { wide } else { 0.0 };
    let patches = (curves.iter().enumerate())
        .map(|(k, c)| {
            let past = [past(ends && k == 0), past(ends && k + 1 == curves.len())];
            ribbon(sheet, c, wide, past)
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(CutAlongError::NoRibbon)?;
    grid_sheet(&[patches], curve.closed, false).map_err(|_| CutAlongError::NoRibbon)
}

/// The faces of a sheet, to ask whether a point lies on it.
pub(super) struct On<'a> {
    sheet: &'a Solid,
    charts: Vec<std::sync::Arc<FaceChart>>,
}

impl On<'_> {
    pub(super) fn new(sheet: &Solid) -> Option<On<'_>> {
        let charts = (sheet.faces.iter())
            .map(|f| FaceChart::shared(&sheet.vertices, &sheet.edges, f).ok())
            .collect::<Option<_>>()?;
        Some(On { sheet, charts })
    }

    /// Whether the point of the sheet below `p` (off it by the sheet's bend
    /// only) is inside it.
    pub(super) fn holds(&self, p: DVec3) -> bool {
        (self.sheet.faces.iter().zip(&self.charts)).any(|(face, chart)| {
            let (uv, foot) = face.surface.closest(p);
            let off = (p - foot).reject_from_normalized(face.normal(uv)).length();
            off <= 10.0 * tol::LINEAR
                && p.distance(foot) <= WIDTHS[1]
                && chart.contains(foot) != Where::Out
        })
    }
}

/// The patch standing on the sheet along `c`, `wide` to each side, running
/// on straight `past` its ends. It has no joint at these: the border of the
/// sheet is there.
fn ribbon(sheet: &Solid, c: &BsplineCurve, wide: f64, past: [f64; 2]) -> Option<BsplineSurface> {
    let [a, b] = c.domain();
    let ts: Vec<f64> = (0..PLACES)
        .map(|k| a + (b - a) * k as f64 / (PLACES - 1) as f64)
        .collect();
    let normals = (ts.iter())
        .map(|&t| support_normal(sheet, c.eval(t)).map(|x| x.0))
        .collect::<Option<Vec<_>>>()?;
    if normals.windows(2).any(|w| w[0].dot(w[1]) < 0.5) {
        return None;
    }
    // Smooth, and the sheet's normal but for a little: the ribbon need only
    // cross the sheet.
    let up = BsplineCurve::interpolate_at(&normals, &ts, 3, false).ok()?;
    let (first, last) = (c.d1(a), c.d1(b));
    let range = [a - past[0] / first.length(), b + past[1] / last.length()];
    // Where the curve bends in a jump: at its repeated knots. A curve fitted
    // very finely is met only span by span: then every knot is a joint.
    let inside = |t: f64| t > range[0] && t < range[1];
    let (knots, smooth) = (c.knots(), (c.degree() - 1).max(1));
    let mut jumps: Vec<f64> = (knots.windows(smooth))
        .filter(|w| w[0] == w[smooth - 1] && inside(w[0]))
        .map(|w| w[0])
        .collect();
    jumps.dedup();
    let every: Vec<f64> = c.breaks().into_iter().filter(|&t| inside(t)).collect();
    let side = |h: f64| {
        let at = |t: f64| {
            let on = t.clamp(a, b);
            let way = if t < a { first } else { last };
            c.eval(on) + way * (t - on) + up.eval(on) * h
        };
        let fitted = |joints: &[f64]| fit_between(&at, range, joints, false, FIT);
        fitted(&jumps).or_else(|| fitted(&every))
    };
    let (low, high) = (side(-wide)?, side(wide)?);
    let end = |p: DVec3, q: DVec3| BsplineCurve::line_segment(p, q, 0.0, 1.0).ok();
    let (first, last) = (end(low.start(), high.start())?, end(low.end(), high.end())?);
    coons(&low, &high, &first, &last).ok()
}
