// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form faces bounded by the four sides of a rectangle of their
//! parameters (docs/design/nurbs-face.md §3, "Whole patches"): swept tubes,
//! lofts, the sides of blades.
//!
//! Refining triangles one by one takes thousands of steps on them and leaves
//! two or three times as many as needed. Here every direction is cut into
//! lines as far apart as the tolerance allows, and the grid of these lines is
//! joined to the samples of the sides, which stay as they are. The middle of
//! every cell is judged like the triangles of the general way; where the grid
//! does not do, that way is taken.

use super::chart::chord_tolerance;
use super::local::LocalTolerance;
use crate::bspline::BsplineSurface;
use crate::steps::Steps;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_4, TAU};

/// Places across at which the distance between two lines is judged.
const PLACES: usize = 17;
/// Halvings of one knot span.
const HALVINGS: usize = 8;
/// Rounds in which lines are put through cells that are too coarse.
const ROUNDS: usize = 4;
/// Nodes beyond which the grid is given up.
const MOST: usize = 1 << 15;

type Point = (DVec2, DVec3);
type Triangle = [DVec3; 3];

/// The surface at a node: point and normal.
type Node = (DVec3, DVec3);

/// The points along the four sides of the rectangle, counter-clockwise from
/// its low corner, every corner in both of its sides.
struct Sides {
    lo: DVec2,
    hi: DVec2,
    along: [Vec<Point>; 4],
}

impl Sides {
    /// `None` when `ring` is not the border of a rectangle, or a side of it is
    /// one point.
    fn of(ring: &[Point]) -> Option<Sides> {
        let (lo, hi) = ring
            .iter()
            .fold((ring.first()?.0, ring[0].0), |(lo, hi), q| {
                (lo.min(q.0), hi.max(q.0))
            });
        let size = hi - lo;
        if !(size.x > tol::PARAM && size.y > tol::PARAM) {
            return None;
        }
        // A point of a side may be off its line by a small part of the rectangle.
        let eps = size * tol::CLOSE;
        let mut ring = ring.to_vec();
        if crate::profile::area(&ring.iter().map(|q| q.0).collect::<Vec<_>>()) < 0.0 {
            ring.reverse();
        }
        let corners = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
        let at = |q: &Point, c: DVec2| (q.0 - c).abs().cmple(eps).all();
        let first = ring.iter().position(|q| at(q, lo))?;
        ring.rotate_left(first);
        ring.push(ring[0]);
        let mut rest = &ring[..];
        let mut along: [Vec<Point>; 4] = Default::default();
        for (k, side) in along.iter_mut().enumerate() {
            let (from, to) = (corners[k], corners[(k + 1) % 4]);
            let end = 1 + rest[1..].iter().position(|q| at(q, to))?;
            let (run, across) = (k % 2, 1 - k % 2);
            let way = (to - from)[run].signum();
            let straight = rest[..=end]
                .iter()
                .all(|q| (q.0[across] - from[across]).abs() <= eps[across]);
            let onward = rest[..=end]
                .windows(2)
                .all(|w| (w[1].0[run] - w[0].0[run]) * way > 0.0);
            let length: f64 = rest[..=end]
                .windows(2)
                .map(|w| w[0].1.distance(w[1].1))
                .sum();
            if !(straight && onward && length > 10.0 * tol::LINEAR) {
                return None;
            }
            *side = rest[..=end].to_vec();
            rest = &rest[end..];
        }
        (rest.len() == 1).then_some(Sides { lo, hi, along })
    }
}

/// How far the grid may be from the surface.
struct Allowed {
    tol: f64,
    /// Where the surface bends gently: between two lines, and over a cell.
    lines: Option<LocalTolerance>,
    cells: Option<LocalTolerance>,
}

impl Allowed {
    fn new(surface: &Surface, border: &[DVec3], steps: Steps) -> Allowed {
        let tol = chord_tolerance(surface, border, steps);
        let step = TAU / steps.turn() as f64;
        // A distance asked for holds everywhere alike.
        let of = |step: f64| match steps.sag {
            Some(_) => None,
            None => LocalTolerance::new(surface, border, step, tol),
        };
        Allowed {
            tol,
            // From the middle to a line half a segment: the two directions
            // together are the three quarters of the general rule.
            lines: of(step * (2.0 / 3.0) * (1.0 + tol::PARAM)),
            cells: of(step),
        }
    }

    fn pass(&self, local: &Option<LocalTolerance>, gap: f64, at: DVec3, ends: &[DVec3]) -> bool {
        let judge = |l: &LocalTolerance| l.judge(gap, at, ends.iter().copied()) <= self.tol;
        gap <= self.tol || local.as_ref().is_some_and(judge)
    }

    /// Whether the surface at `m`, the part `f` of the way from `a` to `b`, is
    /// near enough to the straight line between these. Half of what is allowed:
    /// the other direction needs its own.
    fn between(&self, a: &Node, b: &Node, m: &Node, f: f64) -> bool {
        let gap = 2.0 * (m.0 - a.0.lerp(b.0, f)).dot(m.1).abs();
        self.pass(&self.lines, gap, m.1, &[a.1, b.1])
    }
}

/// The parameter lines across direction `dir`.
struct Lines<'a> {
    b: &'a BsplineSurface,
    dir: usize,
    /// The places on every line.
    places: Vec<f64>,
    allowed: &'a Allowed,
}

/// A line that may be taken: its parameter and the surface at its places.
type Line = (f64, Vec<Node>);

impl Lines<'_> {
    fn at(&self, t: f64) -> Line {
        let node = |&w: &f64| {
            let uv = match self.dir {
                0 => DVec2::new(t, w),
                _ => DVec2::new(w, t),
            };
            (self.b.eval(uv), self.b.normal(uv))
        };
        (t, self.places.iter().map(node).collect())
    }

    /// Whether the surface runs straight enough from line `a` to line `b`,
    /// seen at the lines `between`.
    fn fit(&self, a: &Line, b: &Line, between: &[Line]) -> bool {
        between.iter().all(|m| {
            let f = (m.0 - a.0) / (b.0 - a.0);
            (0..self.places.len()).all(|k| self.allowed.between(&a.1[k], &b.1[k], &m.1[k], f))
        })
    }

    /// Lines from the last in `out` to `b`, near enough to each other. Where
    /// two are, the lines seen between them go along: halves alone are up to
    /// twice as many as needed, and as pieces no two of them can be joined.
    fn halve(&self, out: &mut Vec<Line>, b: Line, left: usize) {
        let a = &out[out.len() - 1];
        let part = |f: f64| self.at(a.0 + (b.0 - a.0) * f);
        let seen = [part(0.25), part(0.5), part(0.75)];
        if left == 0 || self.fit(a, &b, &seen) {
            out.extend(seen);
            out.push(b);
            return;
        }
        let [_, middle, _] = seen;
        self.halve(out, middle, left - 1);
        self.halve(out, b, left - 1);
    }

    /// The parameters of the lines over `[lo, hi]`, its ends among them and at
    /// least one between.
    fn cut(&self, [lo, hi]: [f64; 2]) -> Vec<f64> {
        let mut knots = vec![lo];
        knots.extend((self.b.breaks(self.dir).into_iter()).filter(|&t| t > lo && t < hi));
        knots.push(hi);
        let least = 2 * self.b.degree()[self.dir].max(1);
        let pieces = least.div_ceil(knots.len() - 1);
        let mut fine = vec![self.at(lo)];
        for w in knots.windows(2) {
            for k in 1..=pieces {
                let t = match k == pieces {
                    true => w[1],
                    false => w[0] + (w[1] - w[0]) * k as f64 / pieces as f64,
                };
                self.halve(&mut fine, self.at(t), HALVINGS);
            }
        }
        // As few of them as will do.
        let widest = (hi - lo) / least as f64 * (1.0 + tol::PARAM);
        let last = fine.len() - 1;
        let fits = |a: usize, b: usize| {
            fine[b].0 - fine[a].0 <= widest && self.fit(&fine[a], &fine[b], &fine[a + 1..b])
        };
        let mut taken = vec![0];
        while let Some(&from) = taken.last().filter(|&&k| k < last) {
            let mut to = from + 1;
            while to < last && fits(from, to + 1) {
                to += 1;
            }
            taken.push(to);
        }
        // What is left at the end is shared with the cell before it.
        if let [.., a, b, _] = taken[..] {
            let middle = 0.5 * (fine[a].0 + fine[last].0);
            let k = fine.partition_point(|l| l.0 < middle);
            if k < b && fits(k, last) {
                let n = taken.len();
                taken[n - 2] = k;
            }
        }
        taken.into_iter().map(|k| fine[k].0).collect()
    }
}

/// The surface at every crossing of the lines.
struct Grid {
    lines: [Vec<f64>; 2],
    nodes: Vec<Node>,
}

impl Grid {
    fn new(b: &BsplineSurface, lines: [Vec<f64>; 2]) -> Grid {
        let at = |uv: DVec2| (b.eval(uv), b.normal(uv));
        let nodes = (lines[0].iter())
            .flat_map(|&u| lines[1].iter().map(move |&v| at(DVec2::new(u, v))))
            .collect();
        Grid { lines, nodes }
    }

    fn node(&self, i: usize, j: usize) -> &Node {
        &self.nodes[i * self.lines[1].len() + j]
    }

    /// The corners of cell `(i, j)`, counter-clockwise.
    fn cell(&self, i: usize, j: usize) -> [&Node; 4] {
        [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| self.node(i, j))
    }

    /// The parameters and the surface at the middle of a cell.
    fn middle(&self, b: &BsplineSurface, i: usize, j: usize) -> (DVec2, Node) {
        let half = |l: &[f64], k: usize| 0.5 * (l[k] + l[k + 1]);
        let uv = DVec2::new(half(&self.lines[0], i), half(&self.lines[1], j));
        (uv, (b.eval(uv), b.normal(uv)))
    }

    /// Which diagonal of a cell comes nearer to the surface (0: from the
    /// first corner), and how near.
    fn diagonal(cell: [&Node; 4], m: &Node) -> (usize, f64) {
        let gap = |k: usize| (m.0 - 0.5 * (cell[k].0 + cell[k + 2].0)).dot(m.1).abs();
        match gap(1) < gap(0) {
            true => (1, gap(1)),
            false => (0, gap(0)),
        }
    }

    /// The middles of the cells that are too far from the surface or lean
    /// away from it.
    fn coarse(&self, b: &BsplineSurface, allowed: &Allowed, least: f64) -> Vec<DVec2> {
        let mut out = Vec::new();
        for i in 0..self.lines[0].len() - 1 {
            for j in 0..self.lines[1].len() - 1 {
                let cell = self.cell(i, j);
                let (uv, m) = self.middle(b, i, j);
                let (k, gap) = Grid::diagonal(cell, &m);
                let ends = [cell[k].1, cell[k + 2].1];
                let across = (cell[2].0 - cell[0].0).cross(cell[3].0 - cell[1].0);
                let leans = across.normalize_or_zero().dot(m.1);
                if !(allowed.pass(&allowed.cells, gap, m.1, &ends) && leans >= least) {
                    out.push(uv);
                }
            }
        }
        out
    }
}

/// The triangles between the points `outer` of a side and the points `inner`
/// of the first line beside it, both with their places along the side; the
/// surface is to the left.
fn join(outer: &[(f64, DVec3)], inner: &[(f64, DVec3)], out: &mut Vec<Triangle>) {
    let (mut a, mut b) = (0, 0);
    while a + 1 < outer.len() || b + 1 < inner.len() {
        let outward = b + 1 == inner.len()
            || a + 1 < outer.len() && outer[a + 1].0 + outer[a].0 <= inner[b + 1].0 + inner[b].0;
        if outward {
            out.push([outer[a].1, outer[a + 1].1, inner[b].1]);
            a += 1;
        } else {
            out.push([outer[a].1, inner[b + 1].1, inner[b].1]);
            b += 1;
        }
    }
}

/// The triangles of a face with the border `rings` on the free-form surface
/// `b` (`surface`), counter-clockwise seen along the normal, or against it for
/// a `reversed` face. `None`: not such a face, or not one for a grid.
pub(super) fn patch(
    surface: &Surface,
    b: &BsplineSurface,
    rings: &[Vec<Point>],
    reversed: bool,
    steps: Steps,
) -> Option<Vec<Triangle>> {
    let [ring] = rings else {
        return None;
    };
    let sides = Sides::of(ring)?;
    let border: Vec<DVec3> = ring.iter().map(|q| q.1).collect();
    let allowed = Allowed::new(surface, &border, steps);
    let (lo, hi) = (sides.lo, sides.hi);
    let cut = |dir: usize| {
        let (from, to) = (lo[1 - dir], hi[1 - dir]);
        let place = |k: usize| from + (to - from) * k as f64 / (PLACES - 1) as f64;
        let lines = Lines {
            b,
            dir,
            places: (0..PLACES).map(place).collect(),
            allowed: &allowed,
        };
        lines.cut([lo[dir], hi[dir]])
    };
    let mut lines = [cut(0), cut(1)];
    let leans = (3.0 * TAU / steps.turn() as f64).min(FRAC_PI_4).cos();
    let mut round = 0;
    let grid = loop {
        if lines[0].len() * lines[1].len() > MOST {
            return None;
        }
        let grid = Grid::new(b, lines);
        let coarse = grid.coarse(b, &allowed, leans);
        if coarse.is_empty() {
            break grid;
        }
        round += 1;
        if round == ROUNDS {
            return None;
        }
        lines = grid.lines;
        for (dir, l) in lines.iter_mut().enumerate() {
            l.extend(coarse.iter().map(|uv| uv[dir]));
            l.sort_by(f64::total_cmp);
            l.dedup();
        }
    };
    let (nu, nv) = (grid.lines[0].len(), grid.lines[1].len());
    let mut out = Vec::with_capacity(2 * nu * nv);
    for i in 1..nu - 2 {
        for j in 1..nv - 2 {
            let cell = grid.cell(i, j);
            let k = Grid::diagonal(cell, &grid.middle(b, i, j).1).0;
            let p = |c: usize| cell[(k + c) % 4].0;
            out.extend([[p(0), p(1), p(2)], [p(0), p(2), p(3)]]);
        }
    }
    // Round the sides, each with the line beside it run the same way.
    let inner = |k: usize| -> Vec<(f64, DVec3)> {
        let run = k % 2;
        let beside = [1, nu - 2, nv - 2, 1][k];
        let mut line: Vec<(f64, DVec3)> = (1..grid.lines[run].len() - 1)
            .map(|c| {
                let node = match run {
                    0 => grid.node(c, beside),
                    _ => grid.node(beside, c),
                };
                (grid.lines[run][c], node.0)
            })
            .collect();
        if k >= 2 {
            line.reverse();
        }
        line
    };
    for (k, side) in sides.along.iter().enumerate() {
        // Places grow along the side.
        let way = if k >= 2 { -1.0 } else { 1.0 };
        let outer: Vec<(f64, DVec3)> = side.iter().map(|q| (way * q.0[k % 2], q.1)).collect();
        let inner: Vec<_> = inner(k).into_iter().map(|(t, p)| (way * t, p)).collect();
        join(&outer, &inner, &mut out);
    }
    out.retain(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
    if reversed {
        for t in &mut out {
            t.swap(1, 2);
        }
    }
    Some(out)
}
