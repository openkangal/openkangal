// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parallel curves on a curved support (Parallel Curve on a
//! non-planar surface; the planar case is [`crate::curve_offset`]).
//!
//! Every point of the curve is moved across the support, square to the
//! curve, to the left of the travel seen from the support's normal
//! (negative distances to the right):
//!
//! - **Geodesic:** along the support by the distance (a walk of
//!   [`support::Support`]).
//! - **Euclidean:** to the point of that walk whose straight distance from
//!   the curve point is the distance.
//!
//! The support is a surface without borders or several faces beside each
//! other. What runs off the faces is left out.
//!
//! At a corner of the curve the parallels cross inside the turn, where both
//! end at their crossing. Outside they part: a round corner is the line at
//! the distance from the corner, a sharp one goes on along both parallels
//! until they meet ([`Corners`]).

mod joints;
pub mod support;
#[cfg(test)]
mod tests;

use crate::curve_offset::Corners;
use crate::surface::Surface;
use crate::tol;
use crate::wireframe::{fit, Piece, WireError};
use glam::DVec3;
use joints::{Ends, Joint};
use support::{Reach, Support};

/// Samples along a piece that find where it leaves the support.
const SAMPLES: usize = 32;
/// Halvings that find the end of such a stretch.
const HALVINGS: usize = 40;
/// Pieces that turn less than this (radians) where they meet run on
/// smoothly.
const SMOOTH: f64 = 1e-3;

/// The parallel of `pieces` on `surface` at `distance`, corners outside
/// round (see the module documentation).
///
/// Errors: no pieces or a zero distance (`Empty`, `BadValue("distance")`),
/// a piece off the support (`BadValue("off_support")`), corners whose
/// parallels do not meet (`BadValue("corner")`), a distance nothing of the
/// support is left for (`BadValue("too_far")`), a failed fit (`Fit`).
pub fn parallel_on_surface(
    pieces: &[Piece],
    surface: &Surface,
    distance: f64,
    geodesic: bool,
) -> Result<Vec<Piece>, WireError> {
    parallel_on(
        pieces,
        &Support::surface(surface),
        distance,
        geodesic,
        Corners::Round,
    )
}

/// The parallel of `pieces` on `support`; the errors are those of
/// [`parallel_on_surface`].
pub fn parallel_on(
    pieces: &[Piece],
    support: &Support,
    distance: f64,
    geodesic: bool,
    corners: Corners,
) -> Result<Vec<Piece>, WireError> {
    if pieces.is_empty() {
        return Err(WireError::Empty);
    }
    if !distance.is_finite() || distance.abs() <= tol::LINEAR {
        return Err(WireError::BadValue("distance"));
    }
    let beside = Beside::new(pieces, support, distance, geodesic)?;
    let count = pieces.len();
    let closed = {
        let end = beside.source(count - 1, 1.0).0;
        beside.source(0, 0.0).0.distance(end) <= beside.reach
    };
    let mut ends = vec![Ends::whole(); count];
    // What stands between piece k and the one after it.
    let mut between: Vec<Vec<Piece>> = vec![Vec::new(); count];
    let mut smooth_close = false;
    for a in 0..count {
        let b = (a + 1) % count;
        if b == 0 && !closed {
            break;
        }
        match beside.joint(a, b, corners)? {
            Joint::Smooth => smooth_close = b == 0,
            Joint::Open => {}
            Joint::Filled(list) => between[a] = list,
            Joint::Met { u, v, at } => {
                ends[a].to = (u, Some(at));
                ends[b].from = (v, Some(at));
            }
        }
    }
    let mut out = Vec::new();
    for (k, more) in between.into_iter().enumerate() {
        let e = &ends[k];
        if e.to.0 - e.from.0 <= tol::PARAM {
            return Err(WireError::BadValue("corner"));
        }
        let whole = count == 1 && smooth_close;
        out.extend(beside.fitted(k, e, whole)?);
        out.extend(more);
    }
    if out.is_empty() {
        return Err(WireError::BadValue("too_far"));
    }
    Ok(out)
}

/// The signed distance at which the parallel of `pieces` passes `point`.
///
/// Errors: `BadValue("through")` when the point lies on the curve, beside
/// its ends or off the support.
pub fn distance_through(
    pieces: &[Piece],
    support: &Support,
    point: DVec3,
    geodesic: bool,
) -> Result<f64, WireError> {
    let none = WireError::BadValue("through");
    let beside = Beside::new(pieces, support, 1.0, true)?;
    if !support.holds(point, beside.reach) {
        return Err(none);
    }
    // From the nearest point of the curve, the place whose walk square to
    // the curve ends at the point.
    let (k, mut u) = (0..pieces.len())
        .map(|k| {
            let (c, [a, b]) = &pieces[k];
            let t = c.project_in(point, a.min(*b), a.max(*b));
            (k, (t - a) / (b - a), c.eval(t).distance(point))
        })
        .min_by(|x, y| x.2.total_cmp(&y.2))
        .map(|(k, u, _)| (k, u))
        .ok_or(WireError::Empty)?;
    let (p, t) = beside.source(k, u);
    let (spot, left) = support
        .beside(p, t, 1.0, beside.reach)
        .ok_or(none.clone())?;
    let side = (point - spot.point).dot(left).signum();
    let mut d = spot.point.distance(point);
    if d <= 10.0 * tol::LINEAR {
        return Err(none);
    }
    let at = |u: f64, d: f64| {
        let (p, t) = beside.source(k, u);
        let (spot, dir) = support.beside(p, t, side, beside.reach)?;
        Some(support.walk(spot, dir, Reach::Along(d))?.0.point)
    };
    for _ in 0..40 {
        let here = at(u, d).ok_or(none.clone())?;
        let miss = point - here;
        if miss.length() <= 1e-8 * (1.0 + d) {
            let from = beside.source(k, u).0;
            return Ok(side * if geodesic { d } else { from.distance(point) });
        }
        let (hu, hd) = (1e-5, 1e-5 * d);
        let u1 = if u + hu <= 1.0 { u + hu } else { u - hu };
        let du = (at(u1, d).ok_or(none.clone())? - here) / (u1 - u);
        let dd = (at(u, d + hd)
            .or_else(|| at(u, d - hd))
            .ok_or(none.clone())?
            - here)
            / hd;
        let Some([su, sd]) = joints::least(du, dd, miss) else {
            break;
        };
        let next = (u + su).clamp(0.0, 1.0);
        if (next - u).abs() <= 1e-12 && sd.abs() <= 1e-12 * d {
            break;
        }
        u = next;
        d = (d + sd).clamp(0.2 * d, 5.0 * d);
    }
    Err(none)
}

/// The curve's points moved to its side.
struct Beside<'a> {
    pieces: &'a [Piece],
    support: &'a Support,
    distance: f64,
    geodesic: bool,
    /// How near a point of the curve must be to the support.
    reach: f64,
}

impl<'a> Beside<'a> {
    fn new(
        pieces: &'a [Piece],
        support: &'a Support,
        distance: f64,
        geodesic: bool,
    ) -> Result<Beside<'a>, WireError> {
        let size = pieces
            .iter()
            .map(|(c, [a, b])| c.eval(*a).distance(c.eval(*b)))
            .fold(distance.abs(), f64::max);
        let beside = Beside {
            pieces,
            support,
            distance,
            geodesic,
            reach: (1e-6 * (1.0 + size)).max(10.0 * tol::LINEAR),
        };
        for k in 0..pieces.len() {
            for i in 0..=SAMPLES {
                let p = beside.source(k, i as f64 / SAMPLES as f64).0;
                if !support.holds(p, beside.reach) {
                    return Err(WireError::BadValue("off_support"));
                }
            }
        }
        Ok(beside)
    }

    /// The point of piece `k` at the share `u` of its range, and the unit
    /// tangent of the travel there.
    fn source(&self, k: usize, u: f64) -> (DVec3, DVec3) {
        let (c, [a, b]) = &self.pieces[k];
        let s = a + (b - a) * u;
        let t = c.d1(s).normalize_or_zero();
        (c.eval(s), if b < a { -t } else { t })
    }

    /// How far every point goes.
    fn far(&self) -> Reach {
        if self.geodesic {
            Reach::Along(self.distance.abs())
        } else {
            Reach::Straight(self.distance.abs())
        }
    }

    /// The moved point of piece `k` at `u`; beyond its ends (`u` below 0 or
    /// above 1) of the curve gone on straight over the support, by the
    /// distance per unit of `u`. `None` off the support.
    fn at(&self, k: usize, u: f64) -> Option<DVec3> {
        let inner = u.clamp(0.0, 1.0);
        let (mut p, mut t) = self.source(k, inner);
        if u != inner {
            let on = if u > 1.0 { t } else { -t };
            let (spot, dir) = self.support.along(p, on, self.reach)?;
            let more = Reach::Along((u - inner).abs() * self.distance.abs());
            let (there, dir) = self.support.walk(spot, dir, more)?;
            p = there.point;
            t = if u > 1.0 { dir } else { -dir };
        }
        let (spot, dir) = self.support.beside(p, t, self.distance, self.reach)?;
        Some(self.support.walk(spot, dir, self.far())?.0.point)
    }

    /// The stretches of `[from, to]` of piece `k` whose parallel lies on the
    /// support, each as one curve; `closed`: the whole piece closes smoothly.
    fn fitted(&self, k: usize, ends: &Ends, closed: bool) -> Result<Vec<Piece>, WireError> {
        let (from, to) = (ends.from.0, ends.to.0);
        let share = |i: usize| from + (to - from) * i as f64 / SAMPLES as f64;
        let there: Vec<bool> = (0..=SAMPLES)
            .map(|i| self.at(k, share(i)).is_some())
            .collect();
        // The last share with a parallel between one that has it and one
        // that has not.
        let border = |mut has: f64, mut not: f64| {
            for _ in 0..HALVINGS {
                let m = 0.5 * (has + not);
                if self.at(k, m).is_some() {
                    has = m;
                } else {
                    not = m;
                }
            }
            has
        };
        let mut stretches: Vec<[f64; 2]> = Vec::new();
        let mut start = there[0].then_some(from);
        for i in 1..=SAMPLES {
            match (there[i - 1], there[i]) {
                (false, true) => start = Some(border(share(i), share(i - 1))),
                (true, false) => {
                    if let Some(s) = start.take() {
                        stretches.push([s, border(share(i - 1), share(i))]);
                    }
                }
                _ => {}
            }
        }
        stretches.extend(start.map(|s| [s, to]));
        let whole = stretches.len() == 1 && stretches[0] == [from, to];
        stretches
            .into_iter()
            .filter(|[a, b]| b - a > tol::PARAM)
            .map(|[a, b]| {
                let foot = |u: f64| {
                    let end = |e: (f64, Option<DVec3>)| e.1.filter(|_| u == e.0);
                    end(ends.from)
                        .or_else(|| end(ends.to))
                        .or_else(|| self.at(k, u))
                };
                fit(&foot, a, b, closed && whole)
            })
            .collect()
    }
}
