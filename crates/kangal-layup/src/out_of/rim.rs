// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stretches of the contour of the whole skin, taken over as they are: their
//! corners and curves stay exact.

use crate::area::{Area, Loop, Side, MEET};
use crate::border::on_row;
use glam::DVec3;

/// A place on a loop: number of the side, of the piece of it, share of that.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    side: usize,
    piece: usize,
    share: f64,
    point: DVec3,
}

fn place(l: &Loop, p: DVec3) -> (f64, Place) {
    let mut best = None;
    for (side, s) in l.sides.iter().enumerate() {
        let (off, piece, share) = on_row(&s.points, p);
        if best.is_none_or(|(least, _)| off < least) {
            let point = s.points[piece].lerp(s.points[piece + 1], share);
            let own = Place {
                side,
                piece,
                share,
                point,
            };
            best = Some((off, own));
        }
    }
    let none = Place {
        side: 0,
        piece: 0,
        share: 0.0,
        point: p,
    };
    best.unwrap_or((f64::INFINITY, none))
}

fn loop_of(whole: &Area, p: DVec3) -> Option<(&Loop, Place)> {
    let all = whole.loops.iter().map(|l| (l, place(l, p)));
    let near = all.min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))?;
    Some((near.0, near.1 .1))
}

/// The place of the rim nearest to `p`.
pub(super) fn nearest(whole: &Area, p: DVec3) -> DVec3 {
    loop_of(whole, p).map_or(p, |(_, at)| at.point)
}

/// The whole loop of the rim beside `p`.
pub(super) fn around(whole: &Area, p: DVec3) -> Option<Loop> {
    loop_of(whole, p).map(|(l, _)| l.clone())
}

fn before(side: &Side, at: &Place) -> f64 {
    let own = side.points[..=at.piece].windows(2);
    own.map(|w| w[0].distance(w[1])).sum::<f64>() + side.points[at.piece].distance(at.point)
}

/// From one place of the rim on to another, both on it, cut at its corners.
/// `length`: about how far that is, for places that nearly meet.
pub(super) fn along(whole: &Area, from: DVec3, to: DVec3, length: f64) -> Vec<Side> {
    let Some((l, a)) = loop_of(whole, from) else {
        return Vec::new();
    };
    let (_, b) = place(l, to);
    let round: f64 = l.sides.iter().map(Side::length).sum();
    let till = |p: &Place| {
        let sides = l.sides[..p.side].iter().map(Side::length);
        sides.sum::<f64>() + before(&l.sides[p.side], p)
    };
    let mut way = (till(&b) - till(&a)).rem_euclid(round);
    // Nearly none or nearly all of the loop: the length says which.
    if way - length > 0.5 * round {
        way -= round;
    } else if length - way > 0.5 * round {
        way += round;
    }
    if way <= MEET {
        return match from.distance(to) > 0.0 {
            true => vec![Side {
                points: vec![from, to],
            }],
            false => Vec::new(),
        };
    }
    let mut out = Vec::new();
    let mut left = way;
    let mut points = vec![from];
    let (mut side, mut piece, mut at) = (a.side, a.piece, from);
    // Every piece is passed once, the first one perhaps twice.
    let pieces: usize = l.sides.iter().map(|s| s.points.len()).sum();
    for _ in 0..=pieces {
        let own = &l.sides[side];
        let end = own.points[piece + 1];
        let step = at.distance(end);
        if step + MEET >= left {
            break;
        }
        left -= step;
        at = end;
        if points.last().is_some_and(|p| p.distance(end) > MEET) {
            points.push(end);
        }
        piece += 1;
        if piece + 1 == own.points.len() {
            if points.len() > 1 {
                let corner = points[points.len() - 1];
                out.push(Side { points });
                points = vec![corner];
            }
            (side, piece) = ((side + 1) % l.sides.len(), 0);
        }
    }
    if points.last().is_some_and(|p| p.distance(to) > MEET) || out.is_empty() {
        points.push(to);
        out.push(Side { points });
    } else if let Some(last) = out.last_mut() {
        // It ends in a corner of the rim.
        let n = last.points.len();
        last.points[n - 1] = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 10, anticlockwise from the origin.
    fn square() -> Area {
        let c = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let at = |n: usize| DVec3::new(c[n % 4][0], c[n % 4][1], 0.0);
        let side = |n: usize| Side {
            points: vec![at(n), 0.5 * (at(n) + at(n + 1)), at(n + 1)],
        };
        Area::turned(vec![Loop::new((0..4).map(side).collect()).unwrap()], true)
    }

    #[test]
    fn a_stretch_of_the_rim_keeps_its_corners() {
        let p = |x: f64, y: f64| DVec3::new(x, y, 0.0);
        let s = square();
        let length = |own: &[Side]| own.iter().map(Side::length).sum::<f64>();
        // Over two corners.
        let own = along(&s, p(8.0, 0.0), p(8.0, 10.0), 14.0);
        assert_eq!(own.len(), 3);
        assert!((length(&own) - 14.0).abs() < 1e-9);
        // Over the start of the loop.
        let own = along(&s, p(0.0, 3.0), p(4.0, 0.0), 7.0);
        assert_eq!(own.len(), 2);
        assert!((length(&own) - 7.0).abs() < 1e-9);
        // Up to a corner and no further.
        let own = along(&s, p(5.0, 0.0), p(10.0, 0.0), 5.0);
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].end(), p(10.0, 0.0));
        // Nearly all of it, and nearly none.
        let (a, b) = (p(5.0, 0.0), p(4.9, 0.0));
        assert!((length(&along(&s, a, b, 39.8)) - 39.9).abs() < 1e-9);
        assert!((length(&along(&s, b, a, 0.1)) - 0.1).abs() < 1e-9);
    }
}
