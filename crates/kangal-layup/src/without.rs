// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of an area another one leaves (docs/design/composites.md, "Zones over
//! each other"), and zones made to lie side by side by it.

use crate::area::{Area, Side};
use crate::border::{cut, joined};
use crate::error::LayupError;
use crate::skin::{angle_about, Skin};
use glam::DVec3;
use kangal_kernel::surface::Surface;

/// Two chords of rows that follow one skin within `close` may pass each other
/// this many times as far apart where they cross.
const PASS: f64 = 4.0;

/// Sine of the angle below which two chords run along each other: they have no
/// crossing of their own, their ends say where they part.
const ALONG: f64 = 1e-6;

fn sides(area: &Area) -> impl Iterator<Item = &Side> {
    area.loops.iter().flat_map(|l| &l.sides)
}

fn bounds(points: &[DVec3], by: f64) -> [DVec3; 2] {
    let first = [DVec3::INFINITY, DVec3::NEG_INFINITY];
    let all = points.iter();
    let [low, high] = all.fold(first, |[a, b], p| [a.min(*p), b.max(*p)]);
    [low - by, high + by]
}

fn meet(a: &[DVec3; 2], b: &[DVec3; 2]) -> bool {
    a[0].cmple(b[1]).all() && b[0].cmple(a[1]).all()
}

/// Where two chords cross, seen along the normal of the skin.
fn crossing(skin: &Skin, a: [DVec3; 2], b: [DVec3; 2], close: f64) -> Option<DVec3> {
    let (u, v, w) = (a[1] - a[0], b[1] - b[0], b[0] - a[0]);
    let normal = u.cross(v);
    let size = normal.length();
    if size <= ALONG * u.length() * v.length() || size <= 0.0 {
        return None;
    }
    let across = normal / (size * size);
    let (s, t) = (w.cross(v).dot(across), w.cross(u).dot(across));
    let on = |x: f64| (0.0..=1.0).contains(&x);
    if !(on(s) && on(t)) {
        return None;
    }
    let (p, q) = (a[0] + u * s, b[0] + v * t);
    (p.distance(q) <= PASS * close).then(|| skin.at(0.5 * (p + q), None).point)
}

/// All places where the contours of two areas cross.
fn crossings(skin: &Skin, a: &Area, b: &Area, close: f64) -> Vec<DVec3> {
    let mut out = Vec::new();
    for one in sides(a) {
        let own = bounds(&one.points, close);
        for other in sides(b) {
            if !meet(&own, &bounds(&other.points, close)) {
                continue;
            }
            for p in one.points.windows(2) {
                let box_p = bounds(p, close);
                for q in other.points.windows(2) {
                    if meet(&box_p, &bounds(q, close)) {
                        out.extend(crossing(skin, [p[0], p[1]], [q[0], q[1]], close));
                    }
                }
            }
        }
    }
    out
}

/// How a piece of a contour lies to another area it does not cross.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lies {
    Inside,
    Outside,
    /// On its contour, the same way round.
    With,
    /// On its contour, against it: the two lie side by side there.
    Against,
}

/// Places along a piece at which it is asked how it lies.
const ASKED: usize = 9;

fn lies(skin: &Skin, piece: &Side, area: &Area, close: f64) -> Lies {
    let count = piece.points.len() - 1;
    let step = count.div_ceil(ASKED).max(1);
    let mut farthest: Option<(f64, Lies)> = None;
    for w in piece.points.windows(2).step_by(step) {
        let spot = skin.at(w[0].lerp(w[1], 0.5), None);
        let Some(near) = area.nearest(spot.point, spot.normal) else {
            return Lies::Outside;
        };
        let says = match (near.distance <= close, near.inside) {
            (true, _) if near.along.dot(w[1] - w[0]) >= 0.0 => Lies::With,
            (true, _) => Lies::Against,
            (false, true) => Lies::Inside,
            (false, false) => Lies::Outside,
        };
        if farthest.is_none_or(|(d, _)| near.distance > d) {
            farthest = Some((near.distance, says));
        }
    }
    farthest.map_or(Lies::Outside, |f| f.1)
}

/// The pieces of the contours of an area, cut at `at`.
fn pieces(area: &Area, at: &[DVec3], close: f64) -> Vec<Side> {
    sides(area).flat_map(|s| cut(s, at, close)).collect()
}

/// Pieces put one after another to rings.
fn rings(skin: &Skin, mut left: Vec<Side>, close: f64) -> Result<Vec<Vec<Side>>, LayupError> {
    let mut out = Vec::new();
    // The longest first: one shorter than the tolerance would close at once.
    left.sort_by(|a, b| a.length().total_cmp(&b.length()));
    while let Some(first) = left.pop() {
        let start = first.start();
        let mut ring = vec![first];
        loop {
            let last = &ring[ring.len() - 1];
            let end = last.end();
            if end.distance(start) <= 2.0 * close {
                break;
            }
            let n = last.points.len();
            let (along, normal) = (end - last.points[n - 2], skin.at(end, None).normal);
            let gap = |s: &Side| s.start().distance(end);
            // Where several go on, as at a corner two areas touch in, the one
            // farthest to the left: the area does not cross itself then.
            let left_turn = |s: &Side| angle_about(normal, along, s.points[1] - s.points[0]);
            let near = (0..left.len()).filter(|k| gap(&left[*k]) <= 2.0 * close);
            let next = near.max_by(|a, b| left_turn(&left[*a]).total_cmp(&left_turn(&left[*b])));
            let Some(next) = next else {
                let gaps = left.iter().map(gap);
                let gap = gaps.fold(end.distance(start), f64::min);
                return Err(LayupError::Open { at: end, gap });
            };
            ring.push(left.remove(next));
        }
        out.push(ring);
    }
    Ok(out)
}

/// Twice the flat area a ring goes round. The largest is the outer one.
fn enclosed(ring: &[Side]) -> f64 {
    let points: Vec<DVec3> = ring.iter().flat_map(|s| s.points.iter().copied()).collect();
    let from = points[0];
    let each = points.windows(2).map(|w| (w[0] - from).cross(w[1] - from));
    each.sum::<DVec3>().length()
}

impl Area {
    /// What of it `other` does not cover; `None`: nothing. Contours that run
    /// within `close` of each other are the same line, so an area that only
    /// lies beside the other one comes back as it was.
    pub fn without(
        &self,
        skin: &Skin,
        other: &Area,
        close: f64,
    ) -> Result<Option<Area>, LayupError> {
        if other.is_whole() {
            return Ok(None);
        }
        let around = |a: &Area| {
            let points: Vec<DVec3> = sides(a).flat_map(|s| s.points.iter().copied()).collect();
            bounds(&points, close)
        };
        // Only on a plane: the skin within a contour may bulge out of the
        // box of the contour, and another one lie on the bulge.
        let flat = matches!(skin.single(), Some((Surface::Plane(_), _)));
        if flat && !meet(&around(self), &around(other)) {
            return Ok(Some(self.clone()));
        }
        let mut at = crossings(skin, self, other, close);
        at.extend(sides(self).chain(sides(other)).map(Side::start));
        let mut kept = Vec::new();
        let mut changed = false;
        for piece in pieces(self, &at, close) {
            match lies(skin, &piece, other, close) {
                Lies::Outside | Lies::Against => kept.push(piece),
                Lies::Inside | Lies::With => changed = true,
            }
        }
        for piece in pieces(other, &at, close) {
            if lies(skin, &piece, self, close) == Lies::Inside {
                kept.push(piece.reversed());
                changed = true;
            }
        }
        if !changed {
            return Ok(Some(self.clone()));
        }
        let mut rings = rings(skin, kept, close)?;
        // Slivers narrower than the tolerance are none.
        rings.retain(|r| enclosed(r) > close * r.iter().map(Side::length).sum::<f64>());
        if rings.is_empty() {
            return Ok(None);
        }
        rings.sort_by(|a, b| enclosed(b).total_cmp(&enclosed(a)));
        joined(rings).map(Some)
    }
}

/// Zones as they lie side by side. A zone over the whole skin is what the
/// others leave, wherever it stands in the list, because it is given to say
/// "everywhere else"; of any two others the later one lies over the earlier
/// one, as the later step of a work does. `None`: nothing is left of it.
///
/// Plies are laid zone by zone and end at the borders between them
/// ([`crate::border`]), which are found only where zones do not overlap.
pub fn side_by_side(
    skin: &Skin,
    zones: &[Area],
    close: f64,
) -> Result<Vec<Option<Area>>, LayupError> {
    let over = |n: usize, m: usize| match (zones[n].is_whole(), zones[m].is_whole()) {
        (true, false) => true,
        (false, true) => false,
        _ => m > n,
    };
    let left = |n: usize| -> Result<Option<Area>, LayupError> {
        let mut own = Some(zones[n].clone());
        for m in (0..zones.len()).filter(|m| *m != n && over(n, *m)) {
            let Some(area) = own else { break };
            own = area.without(skin, &zones[m], close)?;
        }
        Ok(own)
    };
    (0..zones.len()).map(left).collect()
}

#[cfg(test)]
#[path = "without_tests.rs"]
mod tests;
