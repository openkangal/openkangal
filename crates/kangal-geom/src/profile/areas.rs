// SPDX-License-Identifier: AGPL-3.0-or-later
//! The areas outlines bound, also where outlines touch, run along each other
//! or cross (docs/design/profiles.md).
//!
//! Outlines that keep clear of each other are told apart by nesting alone:
//! an even depth is material. Outlines that cross do not lie in each other,
//! so they have the same depth and together bound what they cover: two
//! blocks become one, two holes one hole. A place is what the deepest outline
//! round it says. Where outlines meet, their edges are cut at every common
//! place, stretches where two run on each other are taken once, and of the
//! pieces those are kept that have material on one side only. The pieces put
//! together again are outlines that at most touch.

use super::part::{parts_of, Part};
use super::{contains, Loop, LoopKind, Seg};
use crate::bvh::Bvh;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Points nearer to each other are one corner.
pub(super) const SAME: f64 = 4.0 * tol::LINEAR;

/// An area to fill: counter-clockwise outer boundary, clockwise holes.
#[derive(Clone, Debug)]
pub struct Region {
    pub outer: Loop,
    pub holes: Vec<Loop>,
}

/// The areas `loops` bound. A loop in a loop is a hole, one in the hole an
/// island; loops that cross or run along each other are taken together (module
/// documentation).
pub fn regions(loops: &[Loop]) -> Vec<Region> {
    let cut = Cut::new(loops);
    let within = cut.nesting(loops);
    if cut.meet.is_empty() || cut.only_touch() {
        return nested(loops, &within);
    }
    let inside = |p: DVec2| {
        let round = (0..loops.len()).filter(|&l| cut.winding(l, p) != 0);
        let deepest = round.map(|l| within[l].len()).max();
        deepest.is_some_and(|d| d % 2 == 0)
    };
    cut.areas(&inside)
}

/// How many of `loops` each of them lies in; one it crosses is none of them.
pub fn depths(loops: &[Loop]) -> Vec<usize> {
    let within = Cut::new(loops).nesting(loops);
    within.iter().map(Vec::len).collect()
}

/// Groups loops by nesting (even depth = material, odd depth = hole);
/// `within[i]`: the loops loop `i` lies in.
fn nested(loops: &[Loop], within: &[Vec<usize>]) -> Vec<Region> {
    let n = loops.len();
    (0..n)
        .filter(|&i| within[i].len() % 2 == 0)
        .map(|i| Region {
            outer: loops[i].clone(),
            holes: (0..n)
                .filter(|&j| within[j].len() == within[i].len() + 1 && within[j].contains(&i))
                .map(|j| loops[j].reversed())
                .collect(),
        })
        .collect()
}

/// The edges of outlines, cut where they meet.
pub(super) struct Cut {
    /// The edges of every loop as they came.
    pub whole: Vec<Vec<Part>>,
    /// Pairs of loops (or one twice) that meet.
    pub meet: Vec<(usize, usize)>,
    /// The pieces and the loop each is of, in the order they are run through.
    pub pieces: Vec<(usize, Part)>,
    /// Straight strokes along the pieces of every loop.
    strokes: Vec<Vec<DVec2>>,
}

impl Cut {
    pub fn new(loops: &[Loop]) -> Cut {
        let whole: Vec<Vec<Part>> = loops.iter().map(parts_of).collect();
        let all: Vec<(usize, usize)> = (0..whole.len())
            .flat_map(|l| (0..whole[l].len()).map(move |k| (l, k)))
            .collect();
        let part = |i: usize| &whole[all[i].0][all[i].1];
        let boxes: Vec<(DVec3, DVec3)> = (0..all.len())
            .map(|i| {
                let (lo, hi) = part(i).bounds();
                let m = DVec2::splat(tol::LINEAR);
                ((lo - m).extend(-1.0), (hi + m).extend(1.0))
            })
            .collect();
        let tree = Bvh::new(&boxes);
        let mut meet: Vec<(usize, usize)> = Vec::new();
        let mut at: Vec<Vec<DVec2>> = vec![Vec::new(); all.len()];
        for i in 0..all.len() {
            for j in tree.overlapping(boxes[i].0, boxes[i].1) {
                if j <= i {
                    continue;
                }
                // Neighbours have their corner in common and no more: an
                // outline that crosses itself is refused before.
                let ((l, a), (m, b)) = (all[i], all[j]);
                if l == m && (b == a + 1 || a == 0 && b == whole[l].len() - 1) {
                    continue;
                }
                let found = part(i).contacts(part(j), tol::LINEAR);
                if found.is_empty() {
                    continue;
                }
                if !meet.contains(&(l, m)) {
                    meet.push((l, m));
                }
                at[i].extend(&found);
                at[j].extend(&found);
            }
        }
        let mut cut = Cut {
            whole,
            meet,
            pieces: Vec::new(),
            strokes: Vec::new(),
        };
        if cut.meet.is_empty() {
            return cut;
        }
        // One point for every corner and common place.
        let mut corners: Vec<DVec2> = Vec::new();
        let mut one = |p: DVec2| match corners.iter().find(|c| c.distance(p) <= SAME) {
            Some(c) => *c,
            None => {
                corners.push(p);
                p
            }
        };
        for p in cut.whole.iter_mut().flatten() {
            (p.a, p.b) = (one(p.a), one(p.b));
        }
        for (i, found) in at.into_iter().enumerate() {
            let part = &cut.whole[all[i].0][all[i].1];
            let mut stops: Vec<(f64, DVec2)> = found
                .into_iter()
                .map(&mut one)
                .filter(|c| c.distance(part.a) > SAME && c.distance(part.b) > SAME)
                .map(|c| (part.nearest(c), c))
                .collect();
            stops.sort_by(|x, y| x.0.total_cmp(&y.0));
            stops.dedup_by(|x, y| x.1 == y.1);
            cut.pieces
                .extend(part.cut(&stops).into_iter().map(|p| (all[i].0, p)));
        }
        cut.stroked()
    }

    /// One outline by itself.
    pub fn alone(l: &Loop) -> Cut {
        let edges = parts_of(l);
        let cut = Cut {
            pieces: edges.iter().map(|p| (0, p.clone())).collect(),
            whole: vec![edges],
            meet: Vec::new(),
            strokes: Vec::new(),
        };
        cut.stroked()
    }

    fn stroked(mut self) -> Cut {
        self.strokes = vec![Vec::new(); self.whole.len()];
        for (l, p) in &self.pieces {
            self.strokes[*l].extend(p.strokes());
        }
        self
    }

    /// How often loop `l` winds round `p`, a point off its edges.
    pub fn winding(&self, l: usize, p: DVec2) -> i32 {
        let strokes = &self.strokes[l];
        let n = strokes.len();
        let mut turns = 0;
        for i in 0..n {
            let (a, b) = (strokes[i], strokes[(i + 1) % n]);
            if (a.y > p.y) != (b.y > p.y) {
                let left = (b - a).perp_dot(p - a);
                match b.y > a.y {
                    true if left > 0.0 => turns += 1,
                    false if left < 0.0 => turns -= 1,
                    _ => {}
                }
            }
        }
        let own = self.pieces.iter().filter(|e| e.0 == l);
        turns + own.map(|e| e.1.bulge_around(p)).sum::<i32>()
    }

    /// The middles of the pieces of loop `l` with their distances from loop
    /// `other`.
    pub fn middles(&self, l: usize, other: usize) -> impl Iterator<Item = (f64, DVec2)> + '_ {
        let own = self.pieces.iter().filter(move |p| p.0 == l);
        own.map(move |(_, piece)| {
            let m = piece.at(0.5);
            let off = self.whole[other].iter().map(|e| e.distance(m));
            (off.fold(f64::INFINITY, f64::min), m)
        })
    }

    /// Whether the outlines have no more in common than points where they
    /// touch: none crosses another or itself, or runs along another.
    fn only_touch(&self) -> bool {
        self.meet.iter().all(|&(l, m)| {
            l != m
                && [(l, m), (m, l)].iter().all(|&(l, m)| {
                    let mut sides = self
                        .middles(l, m)
                        .map(|(off, p)| (off > SAME).then(|| self.winding(m, p) != 0));
                    let first = sides.next().flatten();
                    first.is_some() && sides.all(|s| s == first)
                })
        })
    }

    /// The loops each loop lies in.
    fn nesting(&self, loops: &[Loop]) -> Vec<Vec<usize>> {
        let outlines: Vec<Vec<DVec2>> = loops.iter().map(Loop::outline).collect();
        let lies_in = |i: usize, j: usize| {
            if !self.meet.contains(&(i.min(j), i.max(j))) {
                return contains(&outlines[j], loops[i].points[0]);
            }
            // Every piece off the other's edges lies inside it, and there is
            // one: the same outline drawn twice is not in itself.
            let mut off = self.middles(i, j).filter(|m| m.0 > SAME).peekable();
            off.peek().is_some() && off.all(|(_, p)| self.winding(j, p) != 0)
        };
        let n = loops.len();
        (0..n)
            .map(|i| (0..n).filter(|&j| j != i && lies_in(i, j)).collect())
            .collect()
    }

    /// The outlines of the places `inside` says are material.
    fn areas(&self, inside: &dyn Fn(DVec2) -> bool) -> Vec<Region> {
        // Of pieces on each other one is enough.
        let mut single: Vec<Part> = Vec::new();
        for (_, p) in &self.pieces {
            let m = p.at(0.5);
            let twice = single.iter().any(|q| {
                (q.a == p.a && q.b == p.b || q.a == p.b && q.b == p.a) && q.distance(m) <= SAME
            });
            if !twice {
                single.push(p.clone());
            }
        }
        let boxes: Vec<(DVec2, DVec2)> = single.iter().map(Part::bounds).collect();
        let edge: Vec<Part> = (0..single.len())
            .filter_map(|k| {
                let p = &single[k];
                let (m, left) = p.beside(k, &single, &boxes);
                match (inside(m + left), inside(m - left)) {
                    (true, false) => Some(p.clone()),
                    (false, true) => Some(p.turned_round()),
                    _ => None,
                }
            })
            .collect();
        let (mut outer, mut holes) = (Vec::new(), Vec::new());
        for l in chained(&edge) {
            // Which way a circle runs only its points tell.
            let signed = match l.kind {
                LoopKind::Circle { .. } => super::area(&l.points),
                LoopKind::Chain => l.exact_area(),
            };
            match signed {
                a if a > tol::LINEAR * tol::LINEAR => outer.push(l),
                a if a < -tol::LINEAR * tol::LINEAR => holes.push(l),
                _ => {}
            }
        }
        outer.sort_by_key(|l| l.src.iter().min().copied());
        let mut out: Vec<Region> = outer
            .into_iter()
            .map(|outer| Region {
                outer,
                holes: Vec::new(),
            })
            .collect();
        let around: Vec<Cut> = out.iter().map(|r| Cut::alone(&r.outer)).collect();
        let size: Vec<f64> = out.iter().map(|r| r.outer.exact_area()).collect();
        for hole in holes {
            let p = parts_of(&hole)[0].at(0.5);
            // The narrowest one round it.
            let round = (0..out.len())
                .filter(|&i| around[i].winding(0, p) != 0)
                .min_by(|&i, &j| size[i].total_cmp(&size[j]));
            if let Some(i) = round {
                out[i].holes.push(hole);
            }
        }
        out
    }
}

/// The edges, material on the left of each, put together to outlines that
/// touch at most: at a corner where more than two end, each wedge of material
/// is gone round, and an outline that comes to a corner twice is two.
fn chained(edges: &[Part]) -> Vec<Loop> {
    // The way an edge leaves (`end` false) or comes to its corner, a little
    // away from it: edges that touch there have parted by then.
    let away = |k: usize, end: bool| {
        let e = &edges[k];
        let corner = if end { e.b } else { e.a };
        let near = edges
            .iter()
            .filter(|x| x.a == corner || x.b == corner)
            .map(|x| x.at(0.5).distance(corner))
            .fold(f64::INFINITY, f64::min);
        let (mut lo, mut hi) = (0.0, 0.5);
        for _ in 0..60 {
            let t = 0.5 * (lo + hi);
            let p = e.at(if end { 1.0 - t } else { t });
            if p.distance(corner) < 0.05 * near {
                lo = t;
            } else {
                hi = t;
            }
        }
        (e.at(if end { 1.0 - hi } else { hi }) - corner).to_angle()
    };
    let mut used = vec![false; edges.len()];
    let mut out = Vec::new();
    for first in 0..edges.len() {
        if used[first] {
            continue;
        }
        let mut path: Vec<usize> = Vec::new();
        let mut now = first;
        loop {
            used[now] = true;
            path.push(now);
            // Round a corner met before: a whole outline.
            let end = edges[now].b;
            if let Some(i) = path.iter().position(|&k| edges[k].a == end) {
                let whole: Vec<&Part> = path.drain(i..).map(|k| &edges[k]).collect();
                out.push(joined(&whole));
                if path.is_empty() {
                    break;
                }
            }
            let come = away(now, true);
            let next = (0..edges.len())
                .filter(|&k| !used[k] && edges[k].a == end)
                .map(|k| {
                    let turn = (come - away(k, false)).rem_euclid(TAU);
                    (if turn < 1e-9 { TAU } else { turn }, k)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match next {
                Some((_, k)) => now = k,
                // An open end: nothing it could bound.
                None => break,
            }
        }
    }
    out
}

/// Edges end to end as an outline; pieces of one line or arc become one again.
fn joined(edges: &[&Part]) -> Loop {
    let goes_on = |p: &Part, q: &Part| {
        p.src == q.src
            && match (&p.seg, &q.seg) {
                (Seg::Line, Seg::Line) => {
                    let (d, e) = (p.b - p.a, q.b - q.a);
                    d.perp_dot(e).abs() <= 1e-9 * d.length() * e.length() && d.dot(e) > 0.0
                }
                (Seg::Arc { .. }, Seg::Arc { .. }) => p.seg == q.seg,
                _ => false,
            }
    };
    let n = edges.len();
    let starts: Vec<usize> = (0..n)
        .filter(|&k| !goes_on(edges[(k + n - 1) % n], edges[k]))
        .collect();
    if let (
        true,
        Seg::Arc {
            center,
            radius,
            ccw,
        },
    ) = (starts.is_empty(), &edges[0].seg)
    {
        let mut points = super::circle_points(*center, *radius);
        if !ccw {
            points.reverse();
        }
        let whole = Loop {
            points,
            kind: LoopKind::Circle {
                center: *center,
                radius: *radius,
            },
            src: vec![edges[0].src],
            segs: Vec::new(),
        };
        return whole;
    }
    Loop {
        points: starts.iter().map(|&k| edges[k].a).collect(),
        kind: LoopKind::Chain,
        src: starts.iter().map(|&k| edges[k].src).collect(),
        segs: starts.iter().map(|&k| edges[k].seg.clone()).collect(),
    }
}

#[cfg(test)]
#[path = "areas_tests.rs"]
mod tests;
