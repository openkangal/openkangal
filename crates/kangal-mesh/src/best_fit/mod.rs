// SPDX-License-Identifier: AGPL-3.0-or-later
//! The place of a scan on what it is a scan of (docs/design/mesh-fit.md, *Best
//! fit*): the motion with the least distances from the surface, found in
//! rounds. Each round looks for the nearest place of every point and moves all
//! towards the planes there (K. Low, 2004). Points that belong to something
//! else are left out by themselves: the share kept is the one with the least
//! distances for its size (J. Phillips and others, 2006).

pub mod eigen;
mod pairs;
mod starts;
#[cfg(test)]
mod tests;

pub use pairs::of_pairs;

use eigen::eigen;
use glam::{DMat3, DQuat, DVec3};

/// A turn, then a shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub turn: DMat3,
    pub shift: DVec3,
}

impl Default for Pose {
    fn default() -> Pose {
        Pose {
            turn: DMat3::IDENTITY,
            shift: DVec3::ZERO,
        }
    }
}

impl Pose {
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.turn * p + self.shift
    }

    /// This one, then a turn of `turn` (its length the angle) about `centre`
    /// and a shift.
    fn then(&self, turn: DVec3, centre: DVec3, shift: DVec3) -> Pose {
        let turn = DMat3::from_quat(DQuat::from_scaled_axis(turn));
        Pose {
            turn: turn * self.turn,
            shift: turn * (self.shift - centre) + centre + shift,
        }
    }
}

/// A place of the scan, with the direction its surface looks there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: DVec3,
    /// Unit length.
    pub normal: DVec3,
}

/// The nearest places of the target; none where a point must not count: beside
/// an open border, or on a part of the target that is left out.
pub type Nearest<'a> = &'a dyn Fn(&[DVec3]) -> Vec<Option<Place>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Points farther than this do not count, mm; 0: any may.
    pub most: f64,
    /// Leave out points that seem to belong to something else.
    pub choose: bool,
}

/// A motion the shape does not hold: a turn about an axis or a shift along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Free {
    /// Through this place.
    pub at: DVec3,
    /// Unit length.
    pub along: DVec3,
    pub is_turn: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    pub pose: Pose,
    /// Of the distances of the points that count, mm.
    pub mean: f64,
    pub rms: f64,
    pub largest: f64,
    /// The share of the points that count.
    pub share: f64,
    pub free: Vec<Free>,
    pub rounds: usize,
    /// It had come to rest.
    pub is_settled: bool,
}

/// Directions of a point and of its nearest place that differ by more than 60
/// degrees belong to two sides of a wall.
const OPPOSITE: f64 = 0.5;
/// The power of the share in the measure of [`keep`].
const SHARE: i32 = 3;
/// At least this part of the points is kept.
const LEAST: usize = 3;
/// A motion with less than this part of the stiffest one is not held.
const HELD: f64 = 1e-3;
const ROUNDS: usize = 60;
/// Of a try from one start: rounds and points.
const TRY: (usize, usize) = (10, 2000);
/// Moved by less than this share of the size, it rests.
const REST: f64 = 1e-9;
/// Ends whose measure is within this factor of the best are as good.
const AS_GOOD: f64 = 1.1;

/// How far off the points of one round lie, those that count first.
struct Look {
    /// The point where it is now, the place, and the distance.
    on: Vec<(DVec3, Place, f64)>,
    /// How many of them count.
    count: usize,
    /// The less the better.
    measure: f64,
}

fn look(points: &[Place], pose: &Pose, near: Nearest, options: &Options, tiny: f64) -> Look {
    let now: Vec<DVec3> = points.iter().map(|p| pose.point(p.at)).collect();
    let places = near(&now);
    let found = points.iter().zip(now).zip(places);
    let mut on: Vec<(DVec3, Place, f64)> = found
        .filter_map(|((p, x), place)| {
            let place = place?;
            let away = x.distance(place.at);
            let is_near = options.most <= 0.0 || away <= options.most;
            let is_same_side = (pose.turn * p.normal).dot(place.normal) >= OPPOSITE;
            (is_near && is_same_side).then_some((x, place, away))
        })
        .collect();
    on.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (count, measure) = keep(&on, points.len(), options.choose, tiny);
    Look { on, count, measure }
}

/// How many of the points count, sorted by distance, and the measure of the
/// fit: the mean square distance over a power of the share of all points.
fn keep(on: &[(DVec3, Place, f64)], all: usize, choose: bool, tiny: f64) -> (usize, f64) {
    let least = if choose {
        all.div_ceil(LEAST)
    } else {
        on.len()
    };
    let mut best = (0, f64::INFINITY);
    let mut sum = 0.0;
    for (k, (_, _, e)) in on.iter().enumerate() {
        // Rounding must not look like a distance.
        sum += e * e + tiny * tiny;
        let count = k + 1;
        if count < least {
            continue;
        }
        let share = count as f64 / all as f64;
        let measure = (sum / count as f64).sqrt() / share.powi(SHARE);
        if measure <= best.1 {
            best = (count, measure);
        }
    }
    best
}

/// A step towards the planes at the nearest places.
struct Step {
    /// In radians.
    turn: DVec3,
    centre: DVec3,
    shift: DVec3,
    free: Vec<Free>,
}

fn step(on: &[(DVec3, Place, f64)]) -> Option<Step> {
    let n = on.len() as f64;
    if on.len() < 6 {
        return None;
    }
    let centre = on.iter().map(|o| o.0).sum::<DVec3>() / n;
    let size = (on.iter().map(|o| o.0.distance_squared(centre)).sum::<f64>() / n).sqrt();
    if !size.is_normal() {
        return None;
    }
    let mut c = [[0.0; 6]; 6];
    let mut b = [0.0; 6];
    for (x, place, _) in on {
        let r = (*x - place.at).dot(place.normal);
        let t = ((*x - centre) / size).cross(place.normal);
        let j = [
            t.x,
            t.y,
            t.z,
            place.normal.x,
            place.normal.y,
            place.normal.z,
        ];
        for k in 0..6 {
            b[k] -= j[k] * r / n;
            for l in 0..6 {
                c[k][l] += j[k] * j[l] / n;
            }
        }
    }
    let (values, vectors) = eigen(c);
    let mut out = [0.0; 6];
    let mut loose = Vec::new();
    for (value, v) in values.iter().zip(vectors) {
        if *value < HELD * values[5] {
            loose.push(v);
            continue;
        }
        let along: f64 = v.iter().zip(b).map(|(v, b)| v * b).sum::<f64>() / value;
        for (o, v) in out.iter_mut().zip(v) {
            *o += along * v;
        }
    }
    Some(Step {
        turn: DVec3::new(out[0], out[1], out[2]) / size,
        centre,
        shift: DVec3::new(out[3], out[4], out[5]),
        free: free_moves(&loose, centre, size),
    })
}

/// The motions `loose` span, as shifts and as turns: several loose ones come
/// mixed, a tube's as two screws in place of a slide and a turn.
fn free_moves(loose: &[[f64; 6]], centre: DVec3, size: f64) -> Vec<Free> {
    // How much each mix of them turns; what is no motion counts as much more.
    const NONE: f64 = 10.0;
    let mut g = [[0.0; 6]; 6];
    for (k, row) in g.iter_mut().enumerate() {
        row[k] = NONE;
    }
    let turn = |v: &[f64; 6]| DVec3::new(v[0], v[1], v[2]);
    for (i, a) in loose.iter().enumerate() {
        for (j, b) in loose.iter().enumerate() {
            g[i][j] = turn(a).dot(turn(b));
        }
    }
    let (_, mixes) = eigen(g);
    let mix = |m: &[f64; 6]| {
        let mut v = [0.0; 6];
        for (own, share) in loose.iter().zip(m) {
            for (v, own) in v.iter_mut().zip(own) {
                *v += share * own;
            }
        }
        free_move(&v, centre, size)
    };
    mixes[..loose.len()].iter().map(mix).collect()
}

/// The motion `v` (a turn over `size`, then a shift) about `centre`, as a turn
/// about an axis where it turns at all.
fn free_move(v: &[f64; 6], centre: DVec3, size: f64) -> Free {
    let turn = DVec3::new(v[0], v[1], v[2]) / size;
    let shift = DVec3::new(v[3], v[4], v[5]);
    if turn.length() * size < 0.1 {
        return Free {
            at: centre,
            along: shift.normalize_or_zero(),
            is_turn: false,
        };
    }
    // The axis runs where the shift across it is made up for by the turn.
    let at = centre + turn.cross(shift) / turn.length_squared();
    Free {
        at,
        along: turn.normalize_or_zero(),
        is_turn: true,
    }
}

/// The best motion of `points` found from `start` in at most `rounds`.
fn follow(
    points: &[Place],
    near: Nearest,
    options: &Options,
    start: Pose,
    rounds: usize,
) -> Option<(Fitted, f64)> {
    let middle = points.iter().map(|p| p.at).sum::<DVec3>() / points.len().max(1) as f64;
    let far = points.iter().map(|p| p.at.distance(middle));
    let size = far.fold(0.0_f64, f64::max);
    if !size.is_normal() {
        return None;
    }
    let tiny = 1e-12 * size;
    let mut pose = start;
    let mut now = look(points, &pose, near, options, tiny);
    let mut free = Vec::new();
    let (mut done, mut is_settled) = (0, false);
    while done < rounds && now.count > 0 {
        done += 1;
        let kept = &now.on[..now.count];
        let s = step(kept)?;
        free.clone_from(&s.free);
        let moved = s.turn.length() * size + s.shift.length();
        if moved <= REST * size {
            pose = pose.then(s.turn, s.centre, s.shift);
            now = look(points, &pose, near, options, tiny);
            is_settled = true;
            break;
        }
        // Too long a step is halved; when none of them helps, the points go
        // straight to their places.
        let mut next = None;
        let mut share = 1.0;
        for _ in 0..6 {
            let to = pose.then(share * s.turn, s.centre, share * s.shift);
            let seen = look(points, &to, near, options, tiny);
            if seen.measure < now.measure {
                next = Some((to, seen));
                break;
            }
            share *= 0.5;
        }
        if next.is_none() {
            let (from, to): (Vec<DVec3>, Vec<DVec3>) =
                kept.iter().map(|(x, place, _)| (*x, place.at)).unzip();
            next = of_pairs(&from, &to).and_then(|p| {
                let to = Pose {
                    turn: p.turn * pose.turn,
                    shift: p.turn * pose.shift + p.shift,
                };
                let seen = look(points, &to, near, options, tiny);
                (seen.measure < now.measure).then_some((to, seen))
            });
        }
        let Some((to, seen)) = next else {
            // No way leads nearer.
            is_settled = true;
            break;
        };
        (pose, now) = (to, seen);
    }
    if now.count == 0 {
        return None;
    }
    let kept = &now.on[..now.count];
    let n = kept.len() as f64;
    let fitted = Fitted {
        pose,
        mean: kept.iter().map(|o| o.2).sum::<f64>() / n,
        rms: (kept.iter().map(|o| o.2 * o.2).sum::<f64>() / n).sqrt(),
        largest: kept.last().map_or(0.0, |o| o.2),
        share: n / points.len() as f64,
        free,
        rounds: done,
        is_settled,
    };
    Some((fitted, now.measure))
}

/// Is `a` another end than `b` for points of `size` about `middle`?
fn is_other(a: &Pose, b: &Pose, middle: DVec3, size: f64) -> bool {
    let axes = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
    let off = |e: DVec3| {
        let p = middle + size * e;
        a.point(p).distance(b.point(p))
    };
    axes.into_iter().map(off).fold(0.0, f64::max) > 0.02 * size
}

/// The motions that bring `points`, spread evenly over the scan, onto the
/// target: the best first, then others that fit nearly as well and end
/// elsewhere, as a part with two like ends has them. `target`: places spread
/// evenly over it. `start`: where to begin; without it all ways round are
/// tried. Empty when nothing fits.
pub fn best_fit(
    points: &[Place],
    target: &[DVec3],
    near: Nearest,
    options: &Options,
    start: Option<Pose>,
) -> Vec<Fitted> {
    if let Some(start) = start {
        let own = follow(points, near, options, start, ROUNDS);
        return own.map(|f| f.0).into_iter().collect();
    }
    let few: Vec<Place> = (points.iter())
        .step_by(points.len().div_ceil(TRY.1).max(1))
        .copied()
        .collect();
    let at: Vec<DVec3> = points.iter().map(|p| p.at).collect();
    let middle = at.iter().sum::<DVec3>() / at.len().max(1) as f64;
    let size = at.iter().map(|p| p.distance(middle)).fold(0.0, f64::max);
    // Before a rough try everything is far, so all of it counts then.
    let tries = starts::starts(&at, target).into_iter();
    let mut ends: Vec<(Fitted, f64)> = tries
        .filter_map(|s| follow(&few, near, options, s, TRY.0))
        .collect();
    ends.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out: Vec<(Fitted, f64)> = Vec::new();
    // The nearest ones go on with all points; the first need not stay it.
    for (end, _) in ends.into_iter().take(6) {
        if out
            .iter()
            .any(|o| !is_other(&o.0.pose, &end.pose, middle, size))
        {
            continue;
        }
        if let Some(done) = follow(points, near, options, end.pose, ROUNDS) {
            if out
                .iter()
                .all(|o| is_other(&o.0.pose, &done.0.pose, middle, size))
            {
                out.push(done);
            }
        }
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    let best = out.first().map_or(0.0, |o| o.1);
    let good = |o: &(Fitted, f64)| o.1 <= AS_GOOD * best + 1e-9 * size;
    out.into_iter().filter(good).map(|o| o.0).collect()
}

/// About `count` places spread evenly over triangles, always the same ones.
pub fn spread_over(points: &[DVec3], triangles: &[[u32; 3]], count: usize) -> Vec<Place> {
    let corners = |t: &[u32; 3]| t.map(|i| points[i as usize]);
    let area = |t: &[u32; 3]| {
        let [a, b, c] = corners(t);
        0.5 * (b - a).cross(c - a).length()
    };
    let whole: f64 = triangles.iter().map(area).sum();
    let mut out = Vec::with_capacity(count);
    if !whole.is_normal() || count == 0 {
        return out;
    }
    let each = whole / count as f64;
    let mut before = 0.0;
    for t in triangles {
        let own = area(t);
        let [a, b, c] = corners(t);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        before += own;
        while (out.len() as f64 + 0.5) * each < before && out.len() < count {
            // Two sequences that fill a square evenly, folded into the triangle.
            let k = out.len() as f64 + 0.5;
            let (mut u, mut v) = ((k * 0.754_877_666).fract(), (k * 0.569_840_291).fract());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            out.push(Place {
                at: a + u * (b - a) + v * (c - a),
                normal,
            });
        }
    }
    out
}
