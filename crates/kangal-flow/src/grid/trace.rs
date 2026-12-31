// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follows a straight line between two points of the fluid through whatever wall stands
//! between them.
//!
//! The distance to the walls is the size of a ball without any, so most lines are free
//! after a look or two. Close to a wall the steps are a hundredth of the line; a wall
//! thinner than such a step shows by the way to it, which turns round.

use crate::region::{Nearest, Walls};
use glam::DVec3;

/// Where a line enters a wall and where it leaves the last one, as parts of its length, and
/// the faces met there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Crossing {
    pub at: [f64; 2],
    pub faces: [u32; 2],
}

/// The shortest step, a point that lies on a wall, and the first step from there, as parts
/// of the line. A wall thinner than the last with a face right on the lines is not seen.
const STEP: f64 = 1e-2;
const ON: f64 = 1e-6;
const FIRST: f64 = 1e-5;
/// A line closer to walls than this with both ends is followed so far beside them: what
/// stands on a wall it runs along would be hidden by that wall.
const CLOSE: f64 = 0.1;

/// And at these parts of that way: a slit lower than the last is closed.
const HEIGHTS: [f64; 5] = [1.0, 0.5, 0.25, 0.125, 0.0625];

/// The wall between two points, each with what is nearest to it. `None`: there is none, or
/// one of the points is not in the fluid.
pub(super) fn between(walls: &dyn Walls, ends: [(DVec3, Nearest); 2]) -> Option<Crossing> {
    let [(a, na), (b, nb)] = ends;
    let long = a.distance(b);
    let low = na.distance.min(nb.distance);
    if low < -ON * long || na.distance + nb.distance >= long {
        return None;
    }
    if na.distance.max(nb.distance) < CLOSE * long {
        if let Some(by) = beside(walls, [a, b], [na, nb]) {
            // What stands there may end before the wall the line runs along, as a blade does
            // before its housing: then the way through the slit is free.
            let mut out = None;
            for height in HEIGHTS {
                let ends = [a, b].map(|p| p + by * height);
                out = Some(both(walls, ends, ends.map(|p| walls.nearest(p)))?);
            }
            return out;
        }
    }
    both(walls, [a, b], [na, nb])
}

/// The way to a line beside this one that is free of the walls at its ends, on the same side.
fn beside(walls: &dyn Walls, ends: [DVec3; 2], away: [Nearest; 2]) -> Option<DVec3> {
    let long = ends[0].distance(ends[1]);
    let ways = (0..27i32).filter(|c| *c != 13).map(|c| {
        let v = glam::IVec3::new(c % 3 - 1, c / 3 % 3 - 1, c / 9 - 1);
        v.as_dvec3().normalize() * (2.0 * CLOSE * long)
    });
    ways.into_iter().find(|by| {
        let there = ends.map(|p| walls.nearest(p + *by).distance);
        there[0] >= CLOSE * long
            && there[1] >= CLOSE * long
            && (0..2).all(|i| entry(walls, ends[i], ends[i] + *by, away[i]).is_none())
    })
}

fn both(walls: &dyn Walls, [a, b]: [DVec3; 2], away: [Nearest; 2]) -> Option<Crossing> {
    let (low, high) = (entry(walls, a, b, away[0]), entry(walls, b, a, away[1]));
    let (low, high) = match (low, high) {
        (None, None) => return None,
        (Some(l), None) => (l, (1.0 - l.0, l.1)),
        (None, Some(h)) => ((1.0 - h.0, h.1), h),
        (Some(l), Some(h)) => (l, h),
    };
    let (mut from, mut to) = (low.0, 1.0 - high.0);
    if from > to {
        from = 0.5 * (from + to);
        to = from;
    }
    Some(Crossing {
        at: [from, to],
        faces: [low.1, high.1],
    })
}

/// How thick a wall is behind the point nearest to `p`, no more than `long`; 0 where there
/// is none.
pub(super) fn thickness(walls: &dyn Walls, p: DVec3, long: f64) -> f64 {
    let n = walls.nearest(p);
    let way = if n.distance.abs() > ON * long {
        ((n.point - p) * n.distance.signum()).try_normalize()
    } else {
        // On the wall the way to it is none: into it the distance falls.
        let step = STEP * long;
        let rise = DVec3::AXES
            .map(|a| walls.nearest(p + a * step).distance - walls.nearest(p - a * step).distance);
        (-DVec3::from_array(rise)).try_normalize()
    };
    let Some(into) = way else {
        return 0.0;
    };
    let at = |deep: f64| walls.nearest(n.point + into * deep).distance;
    let mut high = long;
    if at(high) < 0.0 {
        return high;
    }
    while high > FIRST * long && at(0.5 * high) >= 0.0 {
        high *= 0.5;
    }
    let mut low = 0.5 * high;
    for _ in 0..20 {
        let middle = 0.5 * (low + high);
        if at(middle) < 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

/// Where the way from `a` meets the first wall; `n`: what is nearest to `a`.
fn entry(walls: &dyn Walls, a: DVec3, b: DVec3, n: Nearest) -> Option<(f64, u32)> {
    let long = a.distance(b);
    let dir = (b - a) / long;
    let on = ON * long;
    let mut s = 0.0;
    let mut here = Nearest {
        distance: n.distance.max(0.0),
        ..n
    };
    let mut step = if n.distance < on {
        FIRST * long
    } else {
        n.distance.max(STEP * long)
    };
    let last = long * (1.0 - FIRST);
    loop {
        if s + here.distance > long {
            return None;
        }
        // One look right before the end, which may lie on the far side of a wall.
        let to = if s < last { (s + step).min(last) } else { long };
        let there = walls.nearest(a + dir * to);
        if there.distance < -on {
            return skin(walls, a, dir, [s, to], [here.distance, there.distance])
                .map(|(s, face)| (s / long, face));
        }
        let gone = to - s;
        if gone > here.distance + on && here.distance + there.distance <= gone + on {
            let (from, way) = (a + dir * s, a + dir * to);
            let (v, w) = (from - here.point, way - there.point);
            if v.dot(w) < 0.0 {
                let into = -dir.dot(v) / v.length();
                let at = here.distance / into.max(1e-3);
                return Some(((s + at.min(gone)) / long, here.face));
            }
        }
        if to >= long {
            return None;
        }
        s = to;
        here = Nearest {
            distance: there.distance.max(0.0),
            ..there
        };
        // From the wall itself a short look tells whether the way goes on beside it.
        let lands = here.distance < on && gone > 2.0 * FIRST * long;
        step = if lands {
            FIRST * long
        } else {
            here.distance.max(STEP * long)
        };
    }
}

/// The surface between a point in the fluid and one in the material. Where a wall has an
/// open rim its sides change without a surface: that is none.
fn skin(
    walls: &dyn Walls,
    a: DVec3,
    dir: DVec3,
    [mut low, mut high]: [f64; 2],
    [mut wet, mut dry]: [f64; 2],
) -> Option<(f64, u32)> {
    let width = high - low;
    let mut n = walls.nearest(a + dir * high);
    let mut at = high;
    for i in 0..60 {
        let part = if i % 3 == 2 { 0.5 } else { wet / (wet - dry) };
        at = low + (high - low) * part;
        n = walls.nearest(a + dir * at);
        if n.distance.abs() < 1e-9 * width || high - low < 1e-12 * width {
            break;
        }
        if n.distance > 0.0 {
            (low, wet) = (at, n.distance);
        } else {
            (high, dry) = (at, n.distance);
        }
    }
    (n.distance.abs() < 1e-3 * width).then_some((at, n.face))
}
