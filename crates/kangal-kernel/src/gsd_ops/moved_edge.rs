// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve of an edge moved off its face
//! (docs/design/gsd-offset-extrapolate-blend.md §1).
//!
//! Every point of the edge moves along the normal of the face there. Two
//! things keep a spline from following the moved points, both harmless once
//! known: the parameter of a traced cut runs in jerks, and the normal of a
//! free-form face turns in a jump of its rate where the edge crosses a knot
//! line. [`Rail`] is the edge run through evenly, with the places of those
//! crossings; whatever is laid off it (its offset in front, the one behind,
//! the wall between them) has the same parameters.

use super::fit_curve::{fit_between, fit_evenly};
use super::FIT;
use crate::brep::Edge;
use crate::bspline::{knot_crossings, BsplineCurve, BsplineSurface};
use crate::curve::Curve;
use crate::gsd_surface::to_bspline;
use crate::surface::Surface;
use glam::DVec3;
use std::sync::Arc;

/// Pieces of an edge in each of which it crosses a knot line at most once.
const PIECES: usize = 128;

/// How near the rail runs to a traced edge: what is laid off it is held
/// against [`FIT`].
const EVEN: f64 = 0.2 * FIT;

/// An edge of a face as a curve run through without jerks.
pub(crate) struct Rail {
    curve: Curve,
    range: [f64; 2],
    closed: bool,
    breaks: Vec<f64>,
}

impl Rail {
    /// The rail of `edge` between or beside faces on `surfaces`; its range is
    /// the edge's. `None` when a traced edge cannot be fitted.
    pub fn new(edge: &Edge, surfaces: &[&Surface]) -> Option<Rail> {
        let range = [edge.t0, edge.t1];
        let closed = edge.is_closed();
        let splines: Vec<Arc<BsplineSurface>> =
            surfaces.iter().filter_map(|s| as_bspline(s)).collect();
        let mut breaks: Vec<f64> = Vec::new();
        let curve = if in_jerks(&edge.curve) {
            let at = |t: f64| (edge.eval(t), edge.curve.d1(t).normalize_or_zero());
            Curve::Bspline(Arc::new(fit_evenly(&at, range, closed, EVEN)?))
        } else {
            breaks.extend(bends(&edge.curve));
            edge.curve.clone()
        };
        breaks.extend(splines.iter().flat_map(|s| crossings(s, &curve, range)));
        breaks.sort_by(f64::total_cmp);
        Some(Rail {
            curve,
            range,
            closed,
            breaks,
        })
    }

    pub fn eval(&self, t: f64) -> DVec3 {
        self.curve.eval(t)
    }

    /// The rail as a spline.
    pub fn spline(&self) -> Option<BsplineCurve> {
        to_bspline(&(self.curve.clone(), self.range)).ok()
    }

    /// The spline within [`FIT`] of the rail's points moved by `by`.
    pub fn moved(&self, by: &dyn Fn(DVec3) -> DVec3) -> Option<BsplineCurve> {
        let at = |t: f64| by(self.eval(t));
        fit_between(&at, self.range, &self.breaks, self.closed, FIT)
    }
}

/// Whether the parameter of a curve may jump in speed: at every point a cut
/// was traced by, and at a knot a spline was put together at.
fn in_jerks(curve: &Curve) -> bool {
    match curve {
        Curve::Intersection(_) => true,
        Curve::Bspline(b) => !knots_of(b, 0).is_empty(),
        _ => false,
    }
}

/// The parameters at which a spline bends in a jump.
fn bends(curve: &Curve) -> Vec<f64> {
    match curve {
        Curve::Bspline(b) => knots_of(b, 1),
        _ => Vec::new(),
    }
}

/// The inner knots of a spline at which only `smooth` derivatives are sure to
/// run through.
fn knots_of(b: &BsplineCurve, smooth: usize) -> Vec<f64> {
    let breaks = b.breaks();
    let times = |t: f64| b.knots().iter().filter(|&&k| k == t).count();
    (breaks[1..breaks.len() - 1].iter().copied())
        .filter(|&t| times(t) + smooth >= b.degree())
        .collect()
}

/// The spline form of a surface with knot lines.
fn as_bspline(s: &Surface) -> Option<Arc<BsplineSurface>> {
    match s {
        Surface::Bspline(b) => Some(b.clone()),
        Surface::Sweep(s) => s.to_bspline(),
        Surface::Extrusion(x) => x.to_bspline([0.0, 1.0]).map(Arc::new),
        _ => None,
    }
}

/// The parameters in `range` at which `curve` crosses knot lines of `s`.
fn crossings(s: &BsplineSurface, curve: &Curve, [a, b]: [f64; 2]) -> Vec<f64> {
    let uv_at = |t: f64| s.project(curve.eval(t));
    let ts: Vec<f64> = (0..=PIECES)
        .map(|k| a + (b - a) * k as f64 / PIECES as f64)
        .collect();
    let uvs: Vec<_> = ts.iter().map(|&t| uv_at(t)).collect();
    let domain = s.domain();
    let steps = |k: usize| {
        // Not over the seam, where a parameter jumps back by a period.
        (0..2).all(|dir| {
            (uvs[k + 1][dir] - uvs[k][dir]).abs() < 0.5 * (domain[dir][1] - domain[dir][0])
        })
    };
    (0..PIECES)
        .filter(|&k| steps(k))
        .flat_map(|k| knot_crossings(s, ts[k], ts[k + 1], uvs[k], uvs[k + 1], uv_at))
        .collect()
}
