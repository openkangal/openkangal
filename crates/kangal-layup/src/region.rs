// SPDX-License-Identifier: AGPL-3.0-or-later
//! The area of a skin where a rule holds.
//!
//! The skin is laid out in triangles, small ones where the border can be; where
//! the rule changes along one of their sides the border passes, and between two such places it is followed
//! as closely as any other contour. At the edge of the skin the contour runs
//! along that edge. A part narrower than a triangle can be missed.

use crate::area::{Area, Loop, Side, MEET};
use crate::error::LayupError;
use crate::rule::Rule;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::tess::tessellate;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// Triangles across the largest measure of the skin.
const ACROSS: f64 = 96.0;
/// Triangles a skin is laid out in at most.
const MOST: usize = 400_000;
/// Halvings of a piece of the border.
const DEEPEST: usize = 12;
/// A turn from one piece of the border to the next above this is a corner.
const CORNER: f64 = 25.0;

/// Triangles with common corners. Where the border can pass all sides are
/// shorter than a step.
struct LaidOut {
    points: Vec<DVec3>,
    triangles: Vec<[usize; 3]>,
}

/// The sides of a triangle, in its way round.
fn sides([a, b, c]: [usize; 3]) -> [[usize; 2]; 3] {
    [[a, b], [b, c], [c, a]]
}

/// A side whichever way it is run.
fn either([a, b]: [usize; 2]) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

/// The value of a rule changes by no more than the way gone, so a triangle whose
/// corners all lie farther from the border than its longest side has none in it.
/// Only the others are made finer: a loft is meshed in strips from end to end,
/// and fine all over there would be millions of them.
fn laid_out(skin: &Skin, rule: &Rule, step: f64) -> Result<LaidOut, LayupError> {
    let mut known: HashMap<[i64; 3], usize> = HashMap::new();
    let mut points: Vec<DVec3> = Vec::new();
    // Corners that two faces share are the same to rounding.
    let mut number = |p: DVec3| -> usize {
        let at = p.to_array().map(|v| (v / MEET).round() as i64);
        let near = (0..27).map(|n| [at[0] + n % 3 - 1, at[1] + n / 3 % 3 - 1, at[2] + n / 9 - 1]);
        if let Some(n) = near.into_iter().find_map(|k| known.get(&k)) {
            return *n;
        }
        known.insert(at, points.len());
        points.push(p);
        points.len() - 1
    };
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    for t in tessellate(skin.sheet()).tris {
        let own = t.p.map(&mut number);
        if own[0] != own[1] && own[1] != own[2] && own[2] != own[0] {
            triangles.push(own);
        }
    }
    let mut off: Vec<f64> = Vec::new();
    // Every side that is too long is halved, for both of its triangles at once.
    loop {
        let mut halves: HashMap<[usize; 2], usize> = HashMap::new();
        off.extend(points[off.len()..].iter().map(|p| rule.value(*p).abs()));
        for t in &triangles {
            let own = sides(*t).map(either);
            let long = own.map(|[a, b]| points[a].distance(points[b]));
            let longest = long.into_iter().fold(0.0, f64::max);
            if t.iter().all(|n| off[*n] > longest) {
                continue;
            }
            for (side, _) in own.into_iter().zip(long).filter(|(_, l)| *l > step) {
                if let Entry::Vacant(half) = halves.entry(side) {
                    half.insert(points.len());
                    let [a, b] = side.map(|n| points[n]);
                    points.push(skin.at(0.5 * (a + b), None).point);
                }
            }
        }
        if halves.is_empty() {
            return Ok(LaidOut { points, triangles });
        }
        let mut finer = Vec::with_capacity(2 * triangles.len());
        for t in &triangles {
            let cut = sides(*t).map(|s| halves.get(&either(s)).copied());
            split(*t, cut, &mut finer);
        }
        if finer.len() > MOST {
            return Err(LayupError::Value(
                "the border of the rule is too long for this surface: draw a contour",
            ));
        }
        triangles = finer;
    }
}

/// A triangle cut at the middles of the sides that have one.
fn split(t: [usize; 3], cut: [Option<usize>; 3], out: &mut Vec<[usize; 3]>) {
    // Turned so that the sides with a middle come first.
    let first = match cut.iter().flatten().count() {
        1 => cut.iter().position(Option::is_some),
        2 => cut.iter().position(Option::is_none).map(|n| n + 1),
        _ => None,
    };
    let n = first.unwrap_or(0);
    let [a, b, c] = [0, 1, 2].map(|k| t[(n + k) % 3]);
    match [0, 1, 2].map(|k| cut[(n + k) % 3]) {
        [Some(x), Some(y), Some(z)] => out.extend([[a, x, z], [x, b, y], [z, y, c], [x, y, z]]),
        [Some(x), Some(y), None] => out.extend([[x, b, y], [a, x, y], [a, y, c]]),
        [Some(x), None, None] => out.extend([[a, x, c], [x, b, c]]),
        _ => out.push(t),
    }
}

/// The place between two points of the skin where the rule changes; one of them
/// is inside and the other is not.
fn change(skin: &Skin, rule: &Rule, a: DVec3, b: DVec3) -> DVec3 {
    /// As near as this (mm) it is the border.
    const FOUND: f64 = 1e-9;
    let at = |t: f64| skin.at(a.lerp(b, t), None).point;
    let long = a.distance(b);
    let mut ends = [(0.0, rule.value(a)), (1.0, rule.value(b))];
    let mut place = at(0.5);
    for n in 0..60 {
        let [(low, first), (high, last)] = ends;
        // Where the line between the two values crosses 0, every third time the
        // middle, for rules with a kink. Points on a skin are dear.
        let share = match n % 3 {
            2 => 0.5,
            _ => (first / (first - last)).clamp(0.01, 0.99),
        };
        let t = low + (high - low) * if share.is_finite() { share } else { 0.5 };
        place = at(t);
        let value = rule.value(place);
        if value.abs() <= FOUND || (high - low) * long <= FOUND {
            break;
        }
        ends[usize::from((value <= 0.0) != (first <= 0.0))] = (t, value);
    }
    place
}

/// The border between two of its places, without the first one, so close that
/// no straight piece is further off it than `close`.
fn followed(skin: &Skin, rule: &Rule, [a, b]: [DVec3; 2], close: f64) -> Vec<DVec3> {
    let mut out = Vec::new();
    let mut waiting = vec![(a, b, 0)];
    while let Some((p, q, depth)) = waiting.pop() {
        let spot = skin.at(0.5 * (p + q), None);
        let across = spot.normal.cross(q - p);
        let place = |by: f64| skin.at(spot.point + by * across, None).point;
        // Beside the middle, together as far as the piece is long.
        let [left, right] = [place(0.5), place(-0.5)];
        let changes = (rule.value(left) <= 0.0) != (rule.value(right) <= 0.0);
        let middle = match changes {
            true => change(skin, rule, left, right),
            false => spot.point,
        };
        let off = (middle - p).reject_from((q - p).normalize_or(DVec3::X));
        if depth < DEEPEST && off.length() > close {
            waiting.push((middle, q, depth + 1));
            waiting.push((p, middle, depth + 1));
        } else {
            out.push(q);
        }
    }
    out
}

/// Does a row of points bend sharply from one piece to the next?
fn is_corner(before: DVec3, after: DVec3) -> bool {
    before.angle_between(after).to_degrees() > CORNER
}

/// A row of points, parted where it has a corner.
fn parted(mut row: Vec<DVec3>) -> Vec<Side> {
    let last = row[row.len() - 1];
    row.dedup_by(|b, a| a.distance(*b) <= 10.0 * MEET);
    if let Some(end) = row.last_mut() {
        *end = last;
    }
    let corners = row.windows(3).enumerate();
    let corners = corners.filter(|(_, w)| is_corner(w[1] - w[0], w[2] - w[1]));
    let ends: Vec<usize> = corners.map(|(n, _)| n + 1).chain([row.len() - 1]).collect();
    let mut out = Vec::new();
    let mut from = 0;
    for to in ends {
        if to > from {
            out.push(Side {
                points: row[from..=to].to_vec(),
            });
        }
        from = to;
    }
    out
}

/// The sides of a row that comes back to its start. Where it was begun is a
/// corner only by chance: otherwise the last side goes on in the first.
fn closing(mut row: Vec<DVec3>) -> Vec<Side> {
    let n = row.len();
    row[n - 1] = row[0];
    let mut sides = parted(row);
    if sides.len() < 2 {
        return sides;
    }
    let last = &sides[sides.len() - 1].points;
    let before = last[last.len() - 1] - last[last.len() - 2];
    let after = sides[0].points[1] - sides[0].points[0];
    if !is_corner(before, after) {
        if let Some(mut own) = sides.pop() {
            own.points.extend(&sides[0].points[1..]);
            sides[0] = own;
        }
    }
    sides
}

/// The borders of the rule within the skin, the inside to their left: those
/// that close, and those that end at its edge.
fn borders(
    skin: &Skin,
    rule: &Rule,
    step: f64,
    close: f64,
) -> Result<[Vec<Vec<DVec3>>; 2], LayupError> {
    let LaidOut { points, triangles } = laid_out(skin, rule, step)?;
    let inside: Vec<bool> = points.iter().map(|p| rule.value(*p) <= 0.0).collect();
    let mut at: HashMap<[usize; 2], DVec3> = HashMap::new();
    // From the side where the border comes into a triangle to the one where it
    // leaves it.
    let mut next: HashMap<[usize; 2], [usize; 2]> = HashMap::new();
    let passed = |t: &&[usize; 3]| t.iter().any(|n| inside[*n] != inside[t[0]]);
    for t in triangles.iter().filter(passed) {
        let [a, b, c] = t.map(|n| points[n]);
        let up = skin.at((a + b + c) / 3.0, None).normal;
        // The way round that is to the left seen from the top.
        let t = match up.dot((b - a).cross(c - a)) < 0.0 {
            true => [t[0], t[2], t[1]],
            false => *t,
        };
        let (mut from, mut to) = (None, None);
        for side in sides(t) {
            let [first, second] = side.map(|n| inside[n]);
            if first == second {
                continue;
            }
            let own = either(side);
            at.entry(own)
                .or_insert_with(|| change(skin, rule, points[own[0]], points[own[1]]));
            match first {
                true => from = Some(own),
                false => to = Some(own),
            }
        }
        if let (Some(from), Some(to)) = (from, to) {
            next.insert(from, to);
        }
    }
    let entered: HashSet<[usize; 2]> = next.values().copied().collect();
    let mut order: Vec<[usize; 2]> = next.keys().copied().collect();
    // Those that begin at the edge first; what is left then goes round.
    order.sort_unstable_by_key(|side| (entered.contains(side), *side));
    let [mut closed, mut open] = [Vec::new(), Vec::new()];
    for first in order {
        let mut row = vec![at[&first]];
        let mut now = first;
        while let Some(to) = next.remove(&now) {
            let from = row[row.len() - 1];
            row.extend(followed(skin, rule, [from, at[&to]], close));
            now = to;
        }
        if row.len() > 1 {
            match now == first {
                true => closed.push(row),
                false => open.push(row),
            }
        }
    }
    Ok([closed, open])
}

/// A side of the edge of the skin in pieces that lie inside or outside.
fn pieces(skin: &Skin, rule: &Rule, side: &Side, step: f64, out: &mut Vec<(bool, Side)>) {
    let within = |p: DVec3| rule.value(p) <= 0.0;
    let mut row = vec![side.start()];
    for w in side.points.windows(2) {
        let count = (w[0].distance(w[1]) / step).ceil().max(1.0) as usize;
        for k in 1..=count {
            let before = row[row.len() - 1];
            let p = match k == count {
                true => w[1],
                false => {
                    skin.at(w[0].lerp(w[1], k as f64 / count as f64), None)
                        .point
                }
            };
            if within(before) != within(p) {
                let border = change(skin, rule, before, p);
                row.push(border);
                let points = std::mem::replace(&mut row, vec![border]);
                out.push((within(before), Side { points }));
            }
            row.push(p);
        }
    }
    let last = within(side.end());
    out.push((last, Side { points: row }));
}

/// The edges of the skin as far as they lie inside: whole ones, and runs with
/// both ends on the border.
fn edges(whole: &Area, skin: &Skin, rule: &Rule, step: f64) -> (Vec<Loop>, Vec<Vec<Side>>) {
    let (mut closed, mut open) = (Vec::new(), Vec::new());
    for l in &whole.loops {
        let mut own: Vec<(bool, Side)> = Vec::new();
        for side in &l.sides {
            pieces(skin, rule, side, step, &mut own);
        }
        let Some(gap) = own.iter().position(|p| !p.0) else {
            closed.push(l.clone());
            continue;
        };
        own.rotate_left(gap);
        let mut run = Vec::new();
        for (within, side) in own {
            if within {
                run.push(side);
            } else if !run.is_empty() {
                open.push(std::mem::take(&mut run));
            }
        }
        if !run.is_empty() {
            open.push(run);
        }
    }
    (closed, open)
}

/// The number of the row that begins nearest to `p`, and how far off.
fn nearest(starts: impl Iterator<Item = DVec3>, p: DVec3) -> Option<(usize, f64)> {
    let far = starts.map(|s| s.distance(p)).enumerate();
    far.min_by(|a, b| a.1.total_cmp(&b.1))
}

impl Area {
    /// Where `rule` holds. Its contours follow the border as close as `close`.
    pub fn by_rule(skin: &Skin, rule: &Rule, close: f64) -> Result<Area, LayupError> {
        // A closed skin has no edge; then only the border bounds the area.
        let whole = Area::whole(skin, close).unwrap_or_default();
        let mesh = tessellate(skin.sheet());
        let first = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let all = mesh.tris.iter().flat_map(|t| t.p);
        let (low, high) = all.fold(first, |(a, b), p| (a.min(p), b.max(p)));
        let step = (high - low).max_element() / ACROSS;
        let [closed, mut open] = borders(skin, rule, step, close)?;
        let (mut loops, mut runs) = edges(&whole, skin, rule, step);
        for row in closed {
            loops.push(Loop::new(closing(row))?);
        }
        let unclear =
            LayupError::Value("the border of a rule touches the edge of the surface: move it");
        while let Some(mut own) = runs.pop() {
            // Along the edge, then along the border back to an edge, until it
            // is round.
            loop {
                let end = own[own.len() - 1].end();
                let row = nearest(open.iter().map(|r| r[0]), end);
                let row = row.filter(|r| r.1 <= 2.0 * step).ok_or(unclear.clone())?;
                let mut row = open.swap_remove(row.0);
                let last = row[row.len() - 1];
                let start = own[0].start();
                let further = nearest(runs.iter().map(|r| r[0].start()), last);
                let further = further.filter(|r| r.1 < start.distance(last));
                let to = further.map_or(start, |r| runs[r.0][0].start());
                if to.distance(last) > 2.0 * step {
                    return Err(unclear);
                }
                let n = row.len();
                (row[0], row[n - 1]) = (end, to);
                own.extend(parted(row));
                match further {
                    Some((n, _)) => own.extend(runs.swap_remove(n)),
                    None => break,
                }
            }
            loops.push(Loop::new(own)?);
        }
        if !open.is_empty() {
            return Err(unclear);
        }
        if loops.is_empty() {
            return Err(LayupError::Value(
                "the rule holds nowhere on the surface, or on a part too small to be found",
            ));
        }
        let covers = loops == whole.loops;
        Ok(Area::turned(loops, covers))
    }
}
