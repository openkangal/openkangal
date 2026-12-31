// SPDX-License-Identifier: AGPL-3.0-or-later
//! Areas next to each other: which sides they share, and the outline of
//! several of them together.

use crate::area::{Area, Loop, Side};
use crate::error::LayupError;
use glam::DVec3;

/// A piece of the contour of an area, with the area on its other side.
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    pub side: Side,
    pub area: usize,
    pub neighbour: Option<usize>,
}

/// The distance from a point to a row of points, and where on it: number of the
/// piece and share of it.
pub(crate) fn on_row(points: &[DVec3], p: DVec3) -> (f64, usize, f64) {
    let mut best = (f64::INFINITY, 0, 0.0);
    for (n, w) in points.windows(2).enumerate() {
        let along = w[1] - w[0];
        let t = (p - w[0]).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        let t = t.clamp(0.0, 1.0);
        let d = p.distance(w[0] + along * t);
        if d < best.0 {
            best = (d, n, t);
        }
    }
    best
}

/// The side cut where corners of other areas lie on it.
pub(crate) fn cut(side: &Side, corners: &[DVec3], close: f64) -> Vec<Side> {
    let ends = [side.start(), side.end()];
    let mut at: Vec<(usize, f64, DVec3)> = corners
        .iter()
        .filter(|c| ends.iter().all(|e| e.distance(**c) > close))
        .filter_map(|c| {
            let (d, n, t) = on_row(&side.points, *c);
            (d <= close).then_some((n, t, *c))
        })
        .collect();
    at.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    at.dedup_by(|a, b| a.2.distance(b.2) <= close);
    let mut out = Vec::new();
    let mut points = vec![side.start()];
    let mut next = 1;
    for (n, _, corner) in at {
        points.extend(&side.points[next..=n.max(next - 1)]);
        next = next.max(n + 1);
        let doubled = points.len() > 1 && points[points.len() - 1].distance(corner) <= close;
        if doubled {
            points.pop();
        }
        points.push(corner);
        out.push(Side { points });
        points = vec![corner];
    }
    let rest = &side.points[next..];
    let skip = usize::from(rest.len() > 1 && rest[0].distance(points[0]) <= close);
    points.extend(&rest[skip..]);
    out.push(Side { points });
    out
}

fn same_back_to_back(a: &Side, b: &Side, close: f64) -> bool {
    let middle = a.points[a.points.len() / 2];
    let apart = a.points[0].lerp(a.points[1], 0.5);
    a.start().distance(b.end()) <= close
        && a.end().distance(b.start()) <= close
        && on_row(&b.points, middle).0 <= close
        && on_row(&b.points, apart).0 <= close
}

/// The borders of areas that lie side by side. Sides are the same when they
/// run within `close` of each other.
pub fn borders(areas: &[&Area], close: f64) -> Vec<Border> {
    let corners: Vec<Vec<DVec3>> = areas
        .iter()
        .map(|a| {
            let sides = a.loops.iter().flat_map(|l| &l.sides);
            sides.map(Side::start).collect()
        })
        .collect();
    let mut out = Vec::new();
    for (n, area) in areas.iter().enumerate() {
        let others = (0..areas.len()).filter(|m| *m != n);
        let others: Vec<DVec3> = others.flat_map(|m| corners[m].iter().copied()).collect();
        for side in area.loops.iter().flat_map(|l| &l.sides) {
            out.extend(cut(side, &others, close).into_iter().map(|side| Border {
                side,
                area: n,
                neighbour: None,
            }));
        }
    }
    for i in 0..out.len() {
        let found = (0..out.len()).find(|&j| {
            out[j].area != out[i].area && same_back_to_back(&out[i].side, &out[j].side, close)
        });
        out[i].neighbour = found.map(|j| out[j].area);
    }
    out
}

/// The outline of some of the areas together: rings of borders, each beginning
/// where the one before it ends.
pub fn outline(
    borders: &[Border],
    members: &[usize],
    close: f64,
) -> Result<Vec<Vec<Border>>, LayupError> {
    let outer = |b: &&Border| {
        members.contains(&b.area) && !b.neighbour.is_some_and(|n| members.contains(&n))
    };
    let mut left: Vec<Border> = borders.iter().filter(outer).cloned().collect();
    let mut rings = Vec::new();
    while let Some(first) = left.pop() {
        let start = first.side.start();
        let mut ring = vec![first];
        loop {
            let end = ring[ring.len() - 1].side.end();
            if end.distance(start) <= close {
                break;
            }
            let near = |b: &Border| b.side.start().distance(end);
            let next = (0..left.len()).min_by(|&i, &j| near(&left[i]).total_cmp(&near(&left[j])));
            match next {
                Some(n) if near(&left[n]) <= close => ring.push(left.remove(n)),
                Some(n) => {
                    return Err(LayupError::Open {
                        at: end,
                        gap: near(&left[n]),
                    })
                }
                None => {
                    return Err(LayupError::Open {
                        at: end,
                        gap: end.distance(start),
                    })
                }
            }
        }
        rings.push(ring);
    }
    Ok(rings)
}

/// Rings of borders as an area. Ends that differ within the tolerance are
/// joined.
pub fn area_of(rings: &[Vec<Border>]) -> Result<Area, LayupError> {
    let sides = |ring: &Vec<Border>| ring.iter().map(|b| b.side.clone()).collect();
    joined(rings.iter().map(sides).collect())
}

pub(crate) fn joined(rings: Vec<Vec<Side>>) -> Result<Area, LayupError> {
    let mut loops = Vec::new();
    for mut sides in rings {
        for n in 0..sides.len() {
            let end = sides[n].end();
            let next = (n + 1) % sides.len();
            sides[next].points[0] = end;
        }
        loops.push(Loop::new(sides)?);
    }
    Ok(Area::turned(loops, false))
}
