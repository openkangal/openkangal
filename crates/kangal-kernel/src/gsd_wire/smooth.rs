// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve Smooth (docs/design/curve-smooth.md): the corners and the jumps of
//! curvature of a run of curves taken out within a deviation.
//!
//! Only the surroundings of such a place change. The run is cut a little
//! before and after it, and a curve of degree 5 that takes over the point,
//! the tangent and the curvature at both cuts goes between. The cuts stand
//! as far apart as the deviation lets them, but never past the middle of the
//! way to the next such place, so the rest of the run stays what it was.

use crate::bspline::BsplineCurve;
use crate::curve::Curve;
use crate::tol;
use crate::wireframe::{at_length, length, Piece};
use glam::DVec3;
use std::sync::Arc;

/// A turn (radians) that counts as a corner.
const CORNER: f64 = 1e-4;
/// A jump of curvature smaller than this share of the greater curvature is
/// none.
const JUMP: f64 = 1e-3;
/// Nor is one that turns the shorter curve beside it by less than this
/// (radians): where a straight begins or ends both curvatures are next to
/// nothing, and a share of nothing says nothing.
const FLAT: f64 = 1e-6;
/// Halvings of the way between the cuts until the deviation holds.
const SHORTER: usize = 40;
/// Bisections that then find the longest way that holds it.
const FINER: usize = 12;
/// Checks along a new curve.
const CHECKS: usize = 32;

/// What to take out, and within which deviation (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothOptions {
    pub deviation: f64,
    /// Also where only the curvature jumps.
    pub curvature: bool,
    /// Corners that turn more than this (radians) stay as they are.
    pub sharpest: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Smoothed {
    pub pieces: Vec<Piece>,
    /// The places taken out, and how far the new run leaves the old one.
    pub places: Vec<(DVec3, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmoothError {
    Empty,
    /// The deviation is not above zero.
    Deviation,
    /// The pieces do not follow each other.
    Apart,
    /// Even all over: the deviation is too small for this curve.
    Fine,
}

/// A stretch of the run between two places.
pub(super) struct Stretch {
    pub curve: Curve,
    pub range: [f64; 2],
    long: f64,
}

/// The run at a place: point, unit tangent of the travel, curvature vector.
#[derive(Clone, Copy)]
pub(super) struct State {
    pub p: DVec3,
    pub t: DVec3,
    pub k: DVec3,
}

impl Stretch {
    fn new(curve: &Curve, range: [f64; 2]) -> Stretch {
        Stretch {
            curve: curve.clone(),
            range,
            long: along(curve, range),
        }
    }

    /// The parameter at the length `s` from the start of the travel.
    fn param(&self, s: f64) -> f64 {
        let [a, b] = self.range;
        if b >= a {
            at_length(&self.curve, a, b, s)
        } else {
            at_length(&self.curve, b, a, self.long - s)
        }
    }

    fn state(&self, t: f64) -> State {
        let (d, dd) = (self.curve.d1(t), self.curve.d2(t));
        let u = d.normalize_or_zero();
        State {
            p: self.curve.eval(t),
            t: if self.range[1] < self.range[0] { -u } else { u },
            k: (dd - u * dd.dot(u)) / d.length_squared().max(1e-300),
        }
    }

    /// The state at an end, just inside it: at a knot the derivatives of the
    /// curve may be those of the stretch beside.
    pub fn end(&self, last: bool) -> State {
        let [a, b] = self.range;
        let t = if last { b } else { a };
        let inside = t + (if last { a - b } else { b - a }) * 1e-9;
        State {
            p: self.curve.eval(t),
            ..self.state(inside)
        }
    }

    fn distance(&self, p: DVec3) -> f64 {
        let [a, b] = self.range;
        let t = self.curve.project_in(p, a.min(b), a.max(b));
        self.curve.eval(t).distance(p)
    }
}

fn along(curve: &Curve, [a, b]: [f64; 2]) -> f64 {
    length(curve, a.min(b), a.max(b))
}

/// The pieces cut at the knots where a B-spline is allowed a corner or a
/// jump of curvature: curves from other programs often hold their corners
/// inside.
pub(super) fn stretches(pieces: &[Piece]) -> Vec<Stretch> {
    let mut out = Vec::new();
    for (curve, [a, b]) in pieces {
        let (lo, hi) = (a.min(*b), a.max(*b));
        let mut cuts = vec![lo];
        if let Curve::Bspline(s) = curve {
            let knots = s.knots();
            let near = 1e-9 * (hi - lo);
            let mut k = 0;
            while k < knots.len() {
                let many = knots[k..].iter().take_while(|x| **x == knots[k]).count();
                let inside = knots[k] > lo + near && knots[k] < hi - near;
                if inside && many + 2 > s.degree() {
                    cuts.push(knots[k]);
                }
                k += many;
            }
        }
        cuts.push(hi);
        let mut own: Vec<Stretch> = cuts
            .windows(2)
            .map(|w| Stretch::new(curve, if b < a { [w[1], w[0]] } else { [w[0], w[1]] }))
            .collect();
        if b < a {
            own.reverse();
        }
        out.append(&mut own);
    }
    out
}

/// Does the run need no change where `a` ends and `b` starts? `long` is the
/// length of the shorter of the two.
pub(super) fn runs_on(a: &State, b: &State, long: f64, curvature: bool) -> bool {
    if a.t.angle_between(b.t) > CORNER {
        return false;
    }
    let most = a.k.length().max(b.k.length());
    !curvature || (a.k - b.k).length() <= (JUMP * most).max(FLAT / long)
}

/// The curve from `a` to `b` with their tangents and curvatures.
fn between(a: &State, b: &State, long: f64) -> Option<Curve> {
    let (d0, d1) = (a.t * long, b.t * long);
    let (c0, c1) = (a.k * long * long, b.k * long * long);
    let near = a.p + d0 / 5.0;
    let far = b.p - d1 / 5.0;
    let points = vec![
        a.p,
        near,
        2.0 * near - a.p + c0 / 20.0,
        2.0 * far - b.p + c1 / 20.0,
        far,
        b.p,
    ];
    Some(Curve::Bspline(Arc::new(
        BsplineCurve::bezier(points, None).ok()?,
    )))
}

/// `pieces`, each starting where the one before ends, made smooth.
pub fn smooth(pieces: &[Piece], options: &SmoothOptions) -> Result<Smoothed, SmoothError> {
    if pieces.is_empty() {
        return Err(SmoothError::Empty);
    }
    if !(options.deviation > 0.0 && options.deviation.is_finite()) {
        return Err(SmoothError::Deviation);
    }
    let run = stretches(pieces);
    let n = run.len();
    let ends: Vec<[State; 2]> = run.iter().map(|s| [s.end(false), s.end(true)]).collect();
    let size = ends.iter().map(|e| e[0].p.length()).fold(1.0, f64::max);
    let meet = |a: usize, b: usize| ends[a][1].p.distance(ends[b][0].p) <= 1e-6 * size;
    if (1..n).any(|k| !meet(k - 1, k)) {
        return Err(SmoothError::Apart);
    }
    let closed = meet(n - 1, 0) && (n > 1 || run[0].long > 1e-6 * size);
    // For the end of each stretch: the length cut off it and off the next
    // one, and the curve between.
    let mut cut = vec![[0.0; 2]; n];
    let mut new: Vec<Option<Curve>> = vec![None; n];
    let mut places = Vec::new();
    for a in 0..n {
        let b = (a + 1) % n;
        if b == 0 && !closed {
            continue;
        }
        let long = run[a].long.min(run[b].long);
        if runs_on(&ends[a][1], &ends[b][0], long, options.curvature) {
            continue;
        }
        let turn = ends[a][1].t.angle_between(ends[b][0].t);
        if options.sharpest.is_some_and(|most| turn > most) {
            continue;
        }
        let corner = ends[a][1].p;
        let made = |half: f64| {
            let from = run[a].state(run[a].param(run[a].long - half));
            let to = run[b].state(run[b].param(half));
            let curve = between(&from, &to, 2.0 * half)?;
            let off = (0..=CHECKS)
                .map(|k| curve.eval(k as f64 / CHECKS as f64))
                .map(|p| run[a].distance(p).min(run[b].distance(p)))
                .fold(0.0, f64::max);
            // The corner itself lies off the new curve.
            let t = curve.project_in(corner, 0.0, 1.0);
            Some((off.max(curve.eval(t).distance(corner)), curve))
        };
        let holds = |half: f64| made(half).filter(|(off, _)| *off <= options.deviation);
        let mut half = 0.5 * run[a].long.min(run[b].long);
        let mut best = holds(half);
        let mut over = half;
        for _ in 0..SHORTER {
            if best.is_some() || half <= 10.0 * tol::LINEAR {
                break;
            }
            over = half;
            half *= 0.5;
            best = holds(half);
        }
        let Some(mut found) = best else { continue };
        if over > half {
            for _ in 0..FINER {
                let more = 0.5 * (half + over);
                match holds(more) {
                    Some(better) => (half, found) = (more, better),
                    None => over = more,
                }
            }
        }
        cut[a] = [half, half];
        places.push((corner, found.0));
        new[a] = Some(found.1);
    }
    let mut out = Vec::new();
    for (k, s) in run.iter().enumerate() {
        let before = (k + n - 1) % n;
        let start = cut[before][1];
        let end = s.long - cut[k][0];
        let t = |len: f64, whole: f64, given: f64| match len == whole {
            true => given,
            false => s.param(len),
        };
        // Two new curves may meet in the middle of a stretch.
        if end - start > 10.0 * tol::LINEAR {
            let range = [t(start, 0.0, s.range[0]), t(end, s.long, s.range[1])];
            out.push((s.curve.clone(), range));
        }
        out.extend(new[k].take().map(|c| (c, [0.0, 1.0])));
    }
    Ok(Smoothed {
        pieces: out,
        places,
    })
}

#[cfg(test)]
#[path = "smooth_tests.rs"]
mod tests;
