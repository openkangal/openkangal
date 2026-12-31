// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves along which two surfaces are known to touch
//! (docs/design/intersections.md §9).
//!
//! Where surfaces touch along a curve the general method cannot tell one
//! curve from none or two. Faces, though, often touch along an edge one of
//! them has: a wall and the fillet that runs into it on the other half of a
//! cut body, two tubes put end to end. There the curve is known, and what is
//! left to find out is how far beside it nothing else can be: in a **tube**
//! round the curve the surfaces come apart steadily, on each side to one
//! hand, from within the tolerance to well past it. The search leaves the
//! tube out; the edge stands for all that is in it.

use super::{signed_distance, Aabb};
use crate::curve::Curve;
use crate::intersect::marched::{on_patch, segment_distance};
use crate::kept::Kept;
use crate::recent::Digest;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// Pieces the curve is looked at in.
const PIECES: usize = 96;
/// What is beside the curve is looked at from one in this many points,
/// and from those between two that see it differently.
const STRIDE: usize = 4;
/// Greatest sine between the surfaces along a curve they touch along; at
/// larger angles they cross as any two do.
const TOUCHING: f64 = 1e-2;
/// The surfaces are this far apart at the tube's skin.
const CLEAR: f64 = 10.0 * tol::LINEAR;
/// Most halvings of the tube's radius.
const HALVINGS: usize = 14;

/// A curve two surfaces touch along, and the tube round it.
#[derive(Clone, Debug)]
pub struct KnownContact {
    points: Vec<DVec3>,
    radius: f64,
}

/// What was found along an edge between two surfaces: the same faces meet
/// again in the check of the result, the next fillet, the next preview.
static FOUND: Kept<Option<KnownContact>> = Kept::new(1 << 18);

impl KnownContact {
    /// The contact of `a` and `b` along `curve`, a part `range` of which lies
    /// in both, within `region`. `None` where the surfaces cross plainly, or
    /// where no tube tells the curve from what is beside it.
    pub fn along(
        [a, b]: [&Surface; 2],
        curve: &Curve,
        range: [f64; 2],
        region: &Aabb,
    ) -> Option<KnownContact> {
        // Most edges two faces share are where they cross: one point tells.
        let middle = curve.eval(0.5 * (range[0] + range[1]));
        if in_reach(region, middle) && !touch([a, b], middle) {
            return None;
        }
        let mut key = Digest::new();
        key.surface(a);
        key.surface(b);
        key.curve(curve);
        key.numbers(&range);
        key.points(&[region.min, region.max]);
        let key = key.key();
        if let Some(found) = FOUND.get(key) {
            return found;
        }
        let found = KnownContact::looked_for([a, b], curve, range, region);
        let size = found.as_ref().map_or(1, |c| c.points.len());
        FOUND.put(key, found.clone(), size);
        found
    }

    fn looked_for(
        surfaces: [&Surface; 2],
        curve: &Curve,
        range: [f64; 2],
        region: &Aabb,
    ) -> Option<KnownContact> {
        let points = run(surfaces, curve, range, region);
        if !points.iter().all(|&p| touch(surfaces, p)) {
            return None;
        }
        let radius = clear_radius(surfaces, &points, 0.25 * region.diagonal())?;
        // The polygon runs inside the curve's bends.
        let sagitta = (points.windows(3))
            .map(|w| segment_distance(w[1], w[0], w[2]))
            .fold(0.0, f64::max);
        (points.len() > 1 && radius > 2.0 * sagitta).then(|| KnownContact {
            points,
            radius: radius - sagitta,
        })
    }

    /// Everything the contact is, for a digest.
    pub(super) fn digest(&self, into: &mut Digest) {
        into.points(&self.points);
        into.numbers(&[self.radius]);
    }

    /// Whether the ball round `p` lies in the tube.
    pub fn holds(&self, p: DVec3, ball: f64) -> bool {
        let room = self.radius - ball;
        room > 0.0
            && (self.points.windows(2)).any(|w| {
                p.distance(w[0]) <= room + w[0].distance(w[1])
                    && segment_distance(p, w[0], w[1]) <= room
            })
    }
}

/// Whether a point of an edge in `region`, or beside it by a little, counts.
fn in_reach(region: &Aabb, p: DVec3) -> bool {
    region.distance(p) <= 0.05 * region.diagonal()
}

/// Whether the surfaces are tangent to each other at `p`, a point of both.
fn touch([a, b]: [&Surface; 2], p: DVec3) -> bool {
    let (n, m) = (a.normal(a.project(p)), b.normal(b.project(p)));
    n.cross(m).length() <= TOUCHING
}

/// The largest radius up to `radius` at which the surfaces stand clear of
/// each other on both sides of the curve through `points`.
fn clear_radius(surfaces: [&Surface; 2], points: &[DVec3], radius: f64) -> Option<f64> {
    let a = surfaces[0];
    let mut radius = radius;
    let mut hands = [0.0; 2];
    // How far the surfaces are apart on both sides at a point, seen from it.
    let mut look = |k: usize, radius: &mut f64| -> Option<[f64; 2]> {
        let p = points[k];
        let before = points[k.saturating_sub(1)];
        let after = points[(k + 1).min(points.len() - 1)];
        let across = (a.normal(a.project(p)).cross(after - before)).normalize_or_zero();
        let mut gaps = [0.0; 2];
        for ((hand, gap), way) in (hands.iter_mut().zip(&mut gaps)).zip([across, -across]) {
            (*radius, *gap) = beside(surfaces, p, way, *radius, hand)?;
        }
        Some(gaps)
    };
    let like = |x: f64, y: f64| x == y || (x > 0.5 * y && y > 0.5 * x);
    let last = points.len().checked_sub(1)?;
    let mut seen: Option<(usize, f64, [f64; 2])> = None;
    for k in (0..last).step_by(STRIDE).chain([last]) {
        let gaps = look(k, &mut radius)?;
        if let Some((from, before, was)) = seen {
            let same = before == radius && like(was[0], gaps[0]) && like(was[1], gaps[1]);
            if !same {
                for between in from + 1..k {
                    look(between, &mut radius)?;
                }
            }
        }
        seen = Some((k, radius, gaps));
    }
    Some(radius)
}

/// Points along the curve as far as it lies on both surfaces and in the
/// region: an edge ends at a cut, the surfaces go on touching behind it.
fn run(surfaces: [&Surface; 2], curve: &Curve, [t0, t1]: [f64; 2], region: &Aabb) -> Vec<DVec3> {
    let diagonal = region.diagonal();
    let [lo, hi] = match (curve.domain(), curve.period()) {
        (_, Some(period)) => [t0, t0 + period],
        (Some([lo, hi]), None) => [lo.min(t0), hi.max(t1)],
        (None, None) => [t0 - diagonal, t1 + diagonal],
    };
    let on = |p: DVec3| {
        in_reach(region, p)
            && surfaces
                .iter()
                .all(|s| on_patch(s, p) && signed_distance(s, p).abs() <= tol::LINEAR)
    };
    let step = (t1 - t0) / PIECES as f64;
    let walk = |from: f64, step: f64, end: f64| {
        let mut out = Vec::new();
        for k in 1..=8 * PIECES {
            let t = from + step * k as f64;
            let last = (end - t) * step <= 0.0;
            let p = curve.eval(if last { end } else { t });
            if !on(p) {
                break;
            }
            out.push(p);
            if last {
                break;
            }
        }
        out
    };
    let mut points: Vec<DVec3> = (0..=PIECES)
        .map(|k| curve.eval(t0 + step * k as f64))
        .collect();
    points.extend(walk(t1, step, hi));
    let mut before = walk(t0, -step, lo);
    before.reverse();
    before.extend(points);
    before.retain(|&p| in_reach(region, p));
    before
}

/// The largest radius up to `radius` at which `b` stands clear of `a` beside
/// `p`, going `way` along `a`, coming apart steadily from within the
/// tolerance and to one `hand` along the whole curve (0: not known yet), and
/// how far apart they are there (0 past the edge of a patch).
fn beside(
    [a, b]: [&Surface; 2],
    p: DVec3,
    way: DVec3,
    radius: f64,
    hand: &mut f64,
) -> Option<(f64, f64)> {
    let gap = |s: f64| {
        let q = a.closest(p + way * s).1;
        // Past the edge of a patch the closest point stays behind.
        let (uv, foot) = b.closest(q);
        let aside = (q - foot).reject_from_normalized(b.normal(uv)).length();
        let on = q.distance(p) > 0.5 * s && aside <= tol::LINEAR + 0.1 * q.distance(foot);
        (on && on_patch(a, q) && on_patch(b, q)).then(|| signed_distance(b, q))
    };
    let mut radius = radius;
    for _ in 0..HALVINGS {
        let gaps = [0.03125, 0.0625, 0.125, 0.25, 0.5, 1.0].map(|f| gap(f * radius));
        // Past the edge of a patch there is nothing to tell apart.
        let there: Vec<f64> = gaps.iter().flatten().copied().collect();
        let Some(&last) = there.last() else {
            return Some((radius, 0.0));
        };
        let to = last.signum();
        let steady = there.windows(2).all(|w| {
            let (x, y) = (w[0] * to, w[1] * to);
            x >= -tol::LINEAR && (y > x || y.abs() <= tol::LINEAR)
        });
        if steady && last.abs() >= CLEAR && (*hand == 0.0 || *hand == to) {
            *hand = to;
            return Some((radius, last.abs()));
        }
        // Nearer the edge of a patch the gaps may never grow clear.
        if there.len() < gaps.len() && there.iter().all(|g| g.abs() < CLEAR) {
            return Some((radius, 0.0));
        }
        radius *= 0.5;
    }
    None
}

#[cfg(test)]
#[path = "known_contact_tests.rs"]
mod tests;
