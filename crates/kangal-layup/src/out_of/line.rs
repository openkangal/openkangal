// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smooth sides from the points of a contour, with corners where the solid has
//! them.

use super::cover::{Band, Ground};
use super::grid::RIM;
use crate::area::Side;
use crate::skin::Spot;
use glam::DVec3;
use kangal_kernel::surface::Surface;

/// Points closer than this share of the net say nothing about a direction.
const APART: f64 = 0.15;

/// A bend between two pieces of a contour that is looked at for a corner, and one
/// that is a corner in the end; cosines.
const ASKED: f64 = 0.965;
const CORNER: f64 = 0.9;

/// The lines between the points stay so near to the contour, mm.
const CLOSE: f64 = 0.008;

/// Pieces shorter than this are not halved any more, mm.
pub(super) const SHORT: f64 = 0.05;

/// Points so near to a straight line between two others are left out on a flat
/// skin, mm.
const STRAIGHT: f64 = 1e-4;

fn way(a: &Spot, b: &Spot) -> DVec3 {
    (b.point - a.point).normalize_or_zero()
}

/// Without points that are nearly doubled; the ends stay.
fn thinned(spots: Vec<Spot>, least: f64) -> Vec<Spot> {
    let last = spots[spots.len() - 1];
    let mut out: Vec<Spot> = Vec::with_capacity(spots.len());
    for s in &spots[..spots.len() - 1] {
        if out
            .last()
            .is_none_or(|p| p.point.distance(s.point) >= least)
        {
            out.push(*s);
        }
    }
    while out.len() > 1 && out[out.len() - 1].point.distance(last.point) < least {
        out.pop();
    }
    out.push(last);
    out
}

/// Is the corner where the lines before and after a piece meet one of the
/// contour? Just inside of it is inside, just outside is not.
fn corner(ground: &Ground, band: &Band, [a, b, c, d]: [&Spot; 4]) -> Option<Spot> {
    let (u, w) = (way(a, b), way(c, d));
    if u.dot(w) > ASKED || u == DVec3::ZERO || w == DVec3::ZERO {
        return None;
    }
    let normal = (b.normal + c.normal).normalize_or_zero();
    let across = u.cross(w).dot(normal);
    if across.abs() < 1e-6 {
        return None;
    }
    let gap = c.point - b.point;
    let ahead = gap.cross(w).dot(normal) / across;
    let back = u.cross(gap).dot(normal) / across;
    let reach = 2.0 * ground.grid.width;
    if !(-CLOSE..=reach).contains(&ahead) || !(-CLOSE..=reach).contains(&back) {
        return None;
    }
    let skin = ground.heights.skin;
    let at = skin.at(b.point + u * ahead, Some(b.face));
    let left = normal.cross((u + w).normalize_or(u));
    let beside = |by: f64| skin.at(at.point + left * by, Some(at.face));
    let own = ground.within(&beside(RIM), band) && !ground.within(&beside(-RIM), band);
    own.then_some(at)
}

/// Points between two of the contour until the lines between them are close.
fn follow(ground: &Ground, band: &Band, a: &Spot, b: &Spot, out: &mut Vec<Spot>) {
    let length = a.point.distance(b.point);
    if length < SHORT {
        return;
    }
    let skin = ground.heights.skin;
    let middle = skin.at(0.5 * (a.point + b.point), Some(a.face));
    let left = middle.normal.cross(b.point - a.point).normalize_or_zero();
    let beside = |by: f64| skin.at(middle.point + left * by, Some(middle.face));
    let reach = 0.5 * length;
    if reach <= CLOSE
        || (ground.within(&beside(CLOSE), band) && !ground.within(&beside(-CLOSE), band))
    {
        return;
    }
    let at = |t: f64| beside(reach * (1.0 - 2.0 * t));
    let Some((t, _)) = ground.end(&at, length, band) else {
        return;
    };
    let own = at(t);
    follow(ground, band, a, &own, out);
    out.push(own);
    follow(ground, band, &own, b, out);
}

/// The points of a straight or bent row that are needed.
fn needed(points: &[DVec3], off: f64) -> Vec<DVec3> {
    let (a, b) = (points[0], points[points.len() - 1]);
    let along = b - a;
    let far = |p: DVec3| {
        let t = (p - a).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        p.distance(a + along * t.clamp(0.0, 1.0))
    };
    let worst = (1..points.len() - 1).max_by(|i, j| far(points[*i]).total_cmp(&far(points[*j])));
    match worst.filter(|w| far(points[*w]) > off) {
        None => vec![a, b],
        Some(w) => {
            let mut out = needed(&points[..=w], off);
            out.pop();
            out.extend(needed(&points[w..], off));
            out
        }
    }
}

/// The sides of a run of points of a contour. `closed`: from the last one back
/// to the first one.
pub(super) fn sides(ground: &Ground, spots: Vec<Spot>, closed: bool, band: &Band) -> Vec<Side> {
    let mut spots = spots;
    if closed {
        spots.push(spots[0]);
    }
    let mut spots = thinned(spots, APART * ground.grid.width);
    let mut n = spots.len();
    if n < 2 || (closed && n < 4) {
        return Vec::new();
    }
    // The points round, with the corners that lie between them.
    let mut full: Vec<Spot> = Vec::new();
    if closed {
        spots.pop();
        n -= 1;
    }
    let pieces = if closed { n } else { n - 1 };
    for k in 0..pieces {
        let at = |k: usize| &spots[k % n];
        let (b, c) = (at(k), at(k + 1));
        full.push(*b);
        if !closed && (k == 0 || k + 2 == n) {
            continue;
        }
        if let Some(own) = corner(ground, band, [at(k + n - 1), b, c, at(k + 2)]) {
            full.push(own);
        }
    }
    full.push(if closed { spots[0] } else { spots[n - 1] });
    let mut round = Vec::new();
    for w in full.windows(2) {
        round.push(w[0]);
        follow(ground, band, &w[0], &w[1], &mut round);
    }
    round.push(full[full.len() - 1]);
    let mut points: Vec<DVec3> = round.iter().map(|s| s.point).collect();
    // On a flat skin straight lines get along without points between.
    if matches!(ground.heights.skin.single(), Some((Surface::Plane(_), _))) {
        points = match closed {
            false => needed(&points, STRAIGHT),
            true => {
                let half = points.len() / 2;
                let mut out = needed(&points[..=half], STRAIGHT);
                out.pop();
                out.extend(needed(&points[half..], STRAIGHT));
                out
            }
        };
    }
    split(points, closed)
}

/// Cut at the corners. A closed row begins at one, if it has any.
fn split(mut points: Vec<DVec3>, closed: bool) -> Vec<Side> {
    points.dedup_by(|a, b| a.distance(*b) <= crate::area::MEET);
    let bends = |a: DVec3, b: DVec3, c: DVec3| {
        (b - a).normalize_or_zero().dot((c - b).normalize_or_zero()) < CORNER
    };
    if closed {
        let last = points.len() - 1;
        if points[0].distance(points[last]) <= crate::area::MEET {
            points.pop();
        }
        let n = points.len();
        if n < 3 {
            return Vec::new();
        }
        let first =
            (0..n).find(|&k| bends(points[(k + n - 1) % n], points[k], points[(k + 1) % n]));
        points.rotate_left(first.unwrap_or(0));
        points.push(points[0]);
    }
    let n = points.len();
    if n < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut own = vec![points[0]];
    for k in 1..n {
        own.push(points[k]);
        if k + 1 == n || bends(points[k - 1], points[k], points[k + 1]) {
            out.push(Side { points: own });
            own = vec![points[k]];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> DVec3 {
        DVec3::new(x, y, 0.0)
    }

    #[test]
    fn a_closed_row_is_cut_at_its_corners() {
        // A square of 10 that begins in the middle of a side.
        let row = vec![
            p(5.0, 0.0),
            p(10.0, 0.0),
            p(10.0, 10.0),
            p(0.0, 10.0),
            p(0.0, 0.0),
            p(5.0, 0.0),
        ];
        let own = split(row, true);
        assert_eq!(own.len(), 4);
        assert!(own.iter().all(|s| (s.length() - 10.0).abs() < 1e-12));
        assert_eq!(own[3].end(), own[0].start());
    }

    #[test]
    fn a_straight_row_needs_its_ends_alone() {
        let row: Vec<DVec3> = (0..9).map(|n| p(f64::from(n), 0.0)).collect();
        assert_eq!(needed(&row, 1e-4), [p(0.0, 0.0), p(8.0, 0.0)]);
        let bent = [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 3.0), p(4.0, 5.0)];
        assert_eq!(needed(&bent, 1e-4), [bent[0], bent[1], bent[3]]);
    }
}
