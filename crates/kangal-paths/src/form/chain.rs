// SPDX-License-Identifier: AGPL-3.0-or-later
//! From ways over a part to moves: which way comes next, and how the tool gets
//! from one to the other.

use crate::mill::{lifted, Feeds, Heights};
use crate::moves::Move;
use glam::{DVec2, DVec3, Vec3Swizzles};

/// A way of the tip. A closed one ends where it begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub points: Vec<DVec3>,
    pub closed: bool,
}

/// The way over what is free from one place to another; `None`: lift.
pub type Link<'a> = &'a dyn Fn(DVec3, DVec3) -> Option<Vec<DVec3>>;

impl Chain {
    pub fn length(&self) -> f64 {
        self.points.windows(2).map(|p| p[0].distance(p[1])).sum()
    }

    /// Beginning at its point nearest to `p`, seen from above: a closed way
    /// anywhere, an open one at an end, and only where it may be `turned`.
    pub fn nearest(&self, p: DVec2, turned: bool) -> (f64, Start) {
        let far = |q: &DVec3| q.xy().distance(p);
        let (Some(first), Some(last)) = (self.points.first(), self.points.last()) else {
            return (f64::INFINITY, Start::At(0));
        };
        if self.closed {
            let all = self.points.iter().map(far).enumerate();
            let best = all.min_by(|a, b| a.1.total_cmp(&b.1));
            return best.map_or((far(first), Start::At(0)), |(k, d)| (d, Start::At(k)));
        }
        match turned && far(last) < far(first) {
            true => (far(last), Start::Turned),
            false => (far(first), Start::At(0)),
        }
    }

    pub fn from(&self, start: Start) -> Vec<DVec3> {
        let mut out = self.points.clone();
        match start {
            Start::Turned => out.reverse(),
            Start::At(0) => {}
            Start::At(k) => {
                // Its last point is its first one.
                out.pop();
                out.rotate_left(k.min(self.points.len().saturating_sub(2)));
                out.extend(out.first().copied());
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    At(usize),
    Turned,
}

/// Takes out of `left` the way that begins nearest to `at`, laid out from there.
pub fn next(left: &mut Vec<Chain>, at: Option<DVec3>, turned: bool) -> Option<(Vec<DVec3>, bool)> {
    let p = at.map_or(DVec2::ZERO, |a| a.xy());
    let each = left.iter().map(|c| c.nearest(p, turned)).enumerate();
    let (k, (_, start)) = each.min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))?;
    let own = left.swap_remove(k);
    Some((own.from(start), own.closed))
}

/// Points that lie on the line between their neighbours say nothing.
pub fn without_idle(points: Vec<DVec3>) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::with_capacity(points.len());
    for p in points {
        while let [.., a, b] = out[..] {
            let (whole, part) = (p - a, b - a);
            let on = whole.normalize_or_zero();
            let is_between = part.dot(on) >= 0.0 && part.dot(on) <= whole.length();
            if !is_between || part.cross(on).length() > 1e-7 {
                break;
            }
            out.pop();
        }
        if out.last().is_none_or(|l| l.distance(p) > 1e-9) {
            out.push(p);
        }
    }
    out
}

/// The moves along `groups`, one group after the other, in each the nearest way
/// first. `turned`: open ways may be gone from either end.
pub fn moves(
    groups: Vec<Vec<Chain>>,
    link: Link,
    heights: Heights,
    feeds: Feeds,
    turned: bool,
) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    let cut = |to: DVec3| Move::Line {
        to,
        feed: feeds.cut,
    };
    for mut left in groups {
        while let Some((points, _)) = next(&mut left, at, turned) {
            let Some(&start) = points.first() else {
                continue;
            };
            match at.and_then(|a| link(a, start)) {
                Some(over) => out.extend(over.into_iter().skip(1).map(cut)),
                None => {
                    lifted(&mut out, at, start.xy(), heights.start, heights.travel);
                    out.push(Move::Line {
                        to: start,
                        feed: feeds.down,
                    });
                }
            }
            out.extend(points[1..].iter().copied().map(cut));
            at = points.last().copied();
        }
    }
    out.extend(at.map(|a| Move::Rapid(a.xy().extend(heights.travel))));
    out
}
