// SPDX-License-Identifier: AGPL-3.0-or-later
//! Outlines whose sides are moved outwards along the skin: the ends of plies
//! that run out into a thinner zone.

use crate::area::{Area, Side};
use crate::border::{joined, on_row, Border};
use crate::error::LayupError;
use crate::skin::Skin;
use glam::DVec3;

/// Corners flatter than this (sine) have no single point where both sides,
/// moved by different distances, meet.
const FLAT: f64 = 0.05;

/// Outwards at a point of a side: to the right of the way round.
fn outwards(skin: &Skin, at: DVec3, along: DVec3) -> (DVec3, DVec3) {
    let normal = skin.at(at, None).normal;
    let along = along.reject_from(normal).normalize_or_zero();
    (along.cross(normal), normal)
}

fn directions(side: &Side) -> [DVec3; 2] {
    let p = &side.points;
    let n = p.len();
    [p[1] - p[0], p[n - 1] - p[n - 2]]
}

fn walked(skin: &Skin, from: DVec3, way: DVec3) -> DVec3 {
    let length = way.length();
    if length == 0.0 {
        return from;
    }
    skin.walk(skin.at(from, None), way, length).0.point
}

/// The way along the contour of the neighbour from a corner to where it is
/// `distance` outside of the border.
fn along_neighbour(
    skin: &Skin,
    neighbour: &Area,
    corner: DVec3,
    out: DVec3,
    distance: f64,
    close: f64,
) -> Result<Side, LayupError> {
    let sides = neighbour.loops.iter().flat_map(|l| &l.sides);
    let ways = sides.flat_map(|s| {
        let at = |p: &DVec3| p.distance(corner) <= close;
        let n = s.points.iter().position(at);
        let both = n.map(|n| {
            let ahead: Vec<DVec3> = s.points[n + 1..].to_vec();
            let back: Vec<DVec3> = s.points[..n].iter().rev().copied().collect();
            // A corner of the border may lie within a longer side there.
            [ahead, back]
        });
        let inside = n.is_none().then(|| within(s, corner, close)).flatten();
        both.or(inside).into_iter().flatten()
    });
    // The one that leaves the border most directly.
    let best = ways
        .filter_map(|w| Some(((*w.first()? - corner).normalize_or_zero().dot(out), w)))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let refused = LayupError::Crossed { at: corner };
    let (_, way) = best.filter(|(d, _)| *d > FLAT).ok_or(refused.clone())?;
    let mut points = vec![corner];
    let mut last = 0.0;
    for p in way {
        let d = (p - corner).dot(out);
        let from = points[points.len() - 1];
        if d >= distance {
            let share = (distance - last) / (d - last);
            points.push(skin.at(from.lerp(p, share), None).point);
            return Ok(Side { points });
        }
        last = d;
        points.push(p);
    }
    Err(refused)
}

/// Both ways from a corner within a side.
fn within(side: &Side, corner: DVec3, close: f64) -> Option<[Vec<DVec3>; 2]> {
    let n = side.points.windows(2).position(|w| {
        let along = w[1] - w[0];
        let t = (corner - w[0]).dot(along) / along.length_squared();
        (0.0..=1.0).contains(&t) && corner.distance(w[0] + along * t) <= close
    })?;
    let ahead = side.points[n + 1..].to_vec();
    let back = side.points[..=n].iter().rev().copied().collect();
    Some([ahead, back])
}

/// How the outline goes round a corner: the end of the side before, the start
/// of the side after, and what lies between them.
struct Corner {
    end: DVec3,
    start: DVec3,
    between: Option<Side>,
}

fn corner(
    skin: &Skin,
    areas: &[&Area],
    [before, after]: [&Border; 2],
    [d0, d1]: [f64; 2],
    close: f64,
) -> Result<Corner, LayupError> {
    let at = before.side.end();
    let (o0, _) = outwards(skin, at, directions(&before.side)[1]);
    let (o1, _) = outwards(skin, at, directions(&after.side)[0]);
    let neighbour = |b: &Border| b.neighbour.map(|n| areas[n]);
    let lost = LayupError::Crossed { at };
    let single = |p: DVec3| Corner {
        end: p,
        start: p,
        between: None,
    };
    if d0 == 0.0 && d1 == 0.0 {
        return Ok(single(at));
    }
    if d1 == 0.0 {
        let to = neighbour(before).ok_or(lost)?;
        let way = along_neighbour(skin, to, at, o0, d0, close)?.reversed();
        if lies_on(&way, &after.side, close) {
            return Ok(single(way.start()));
        }
        return Ok(Corner {
            end: way.start(),
            start: at,
            between: Some(way),
        });
    }
    if d0 == 0.0 {
        let to = neighbour(after).ok_or(lost)?;
        let way = along_neighbour(skin, to, at, o1, d1, close)?;
        if lies_on(&way, &before.side, close) {
            return Ok(single(way.end()));
        }
        return Ok(Corner {
            end: at,
            start: way.end(),
            between: Some(way),
        });
    }
    let (cos, sin) = (o0.dot(o1), o0.cross(o1).length());
    if sin > FLAT {
        // v · o0 = d0, v · o1 = d1.
        let v = (o0 * (d0 - d1 * cos) + o1 * (d1 - d0 * cos)) / (sin * sin);
        return Ok(single(walked(skin, at, v)));
    }
    if cos < 0.0 {
        return Err(lost);
    }
    if (d0 - d1).abs() <= close {
        return Ok(single(walked(skin, at, 0.5 * (o0 * d0 + o1 * d1))));
    }
    let (end, start) = (walked(skin, at, o0 * d0), walked(skin, at, o1 * d1));
    Ok(Corner {
        end,
        start,
        between: Some(Side {
            points: vec![end, start],
        }),
    })
}

/// Does the way go along this side? Then the side is cut and there is nothing
/// between.
fn lies_on(way: &Side, side: &Side, close: f64) -> bool {
    way.points
        .iter()
        .all(|p| on_row(&side.points, *p).0 <= close)
}

/// The part of a side that stays where it is, between two places on it.
fn cut(side: &Side, start: DVec3, end: DVec3) -> Side {
    let place = |p: DVec3| {
        let (_, n, share) = on_row(&side.points, p);
        n as f64 + share
    };
    let (from, to) = (place(start), place(end));
    let inner = side.points.iter().enumerate();
    let inner = inner.filter(|(n, _)| (*n as f64) > from + 1e-9 && (*n as f64) < to - 1e-9);
    let mut points = vec![start];
    points.extend(inner.map(|(_, p)| *p));
    points.push(end);
    Side { points }
}

/// A side moved outwards, between its new ends.
fn side(
    skin: &Skin,
    side: &Side,
    distance: f64,
    start: DVec3,
    end: DVec3,
) -> Result<Side, LayupError> {
    if distance == 0.0 {
        let whole = start == side.start() && end == side.end();
        return Ok(if whole {
            side.clone()
        } else {
            cut(side, start, end)
        });
    }
    let p = &side.points;
    let mut inner = Vec::new();
    for w in p.windows(3) {
        let along = w[2] - w[0];
        let (out, _) = outwards(skin, w[1], along);
        inner.push((walked(skin, w[1], out * distance), along));
    }
    // Between the new corners only, each asked of the half next to it: a side
    // may go round and come back.
    let half = inner.len() / 2;
    let between = |(n, (q, along)): &(usize, &(DVec3, DVec3))| match *n < half {
        true => (*q - start).dot(*along) > 0.0,
        false => (end - *q).dot(*along) > 0.0,
    };
    let kept: Vec<(DVec3, DVec3)> = (inner.iter().enumerate())
        .filter(between)
        .map(|(_, q)| *q)
        .collect();
    // Drawn in farther than it is bent, a side turns round.
    let turned = kept
        .windows(2)
        .find(|w| (w[1].0 - w[0].0).dot(w[0].1) < 0.0);
    if let Some(w) = turned.filter(|_| distance < 0.0) {
        return Err(LayupError::Crossed { at: w[0].0 });
    }
    let mut points = vec![start];
    points.extend(kept.iter().map(|q| q.0));
    points.push(end);
    let forward = points.windows(2).map(|w| w[1] - w[0]).sum::<DVec3>();
    if forward.dot(side.end() - side.start()) <= 0.0 && side.start() != side.end() {
        return Err(LayupError::Crossed { at: start });
    }
    Ok(Side { points })
}

/// The rings with every border moved outwards by its distance (0 or more; the
/// function is asked for each border). Where a moved border leaves the edge
/// of the part, the new outline follows the edge of the neighbour.
pub fn moved(
    skin: &Skin,
    areas: &[&Area],
    rings: &[Vec<Border>],
    distance: impl Fn(&Border) -> f64,
    close: f64,
) -> Result<Area, LayupError> {
    let mut all = rings.iter().flatten().map(&distance);
    if all.any(|d| !(d >= 0.0 && d.is_finite())) {
        return Err(LayupError::Value("a ply runs out by 0 or more"));
    }
    shifted(skin, areas, rings, distance, close)
}

/// The area with its contours moved inwards by `by` all round, holes grown by
/// as much; below 0 it is let out, as far as the skin goes. Refused where the
/// contour would cross itself.
pub fn cut_back(skin: &Skin, area: &Area, by: f64, close: f64) -> Result<Area, LayupError> {
    if !by.is_finite() {
        return Err(LayupError::Value("a contour is cut back by a length"));
    }
    if by == 0.0 {
        return Ok(area.clone());
    }
    let border = |side: &Side| Border {
        side: side.clone(),
        area: 0,
        neighbour: None,
    };
    let rings: Vec<Vec<Border>> = (area.loops.iter())
        .map(|l| l.sides.iter().map(border).collect())
        .collect();
    let out = shifted(skin, &[area], &rings, |_| -by, close)?;
    for (own, old) in out.loops.iter().zip(&area.loops) {
        for (side, before) in own.sides.iter().zip(&old.sides) {
            // Two sides that have passed each other run the other way.
            let along = |s: &Side| s.end() - s.start();
            if along(side).dot(along(before)) < 0.0 {
                return Err(LayupError::Crossed { at: side.start() });
            }
            // What is let out does not leave the skin.
            for p in &side.points {
                skin.on(*p)?;
            }
        }
    }
    Ok(out)
}

fn shifted(
    skin: &Skin,
    areas: &[&Area],
    rings: &[Vec<Border>],
    distance: impl Fn(&Border) -> f64,
    close: f64,
) -> Result<Area, LayupError> {
    let mut out = Vec::new();
    for ring in rings {
        let n = ring.len();
        let by: Vec<f64> = ring.iter().map(&distance).collect();
        if by.iter().any(|d| !d.is_finite()) {
            return Err(LayupError::Value("the edge of a ply is moved by a length"));
        }
        let mut corners = Vec::with_capacity(n);
        for i in 0..n {
            let j = (i + 1) % n;
            let own = [&ring[i], &ring[j]];
            corners.push(corner(skin, areas, own, [by[i], by[j]], close)?);
        }
        let mut sides = Vec::new();
        for i in 0..n {
            let start = corners[(i + n - 1) % n].start;
            sides.push(side(skin, &ring[i].side, by[i], start, corners[i].end)?);
            sides.extend(corners[i].between.clone());
        }
        out.push(sides);
    }
    joined(out)
}
