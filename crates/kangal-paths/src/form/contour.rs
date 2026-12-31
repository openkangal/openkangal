// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a tool is free at a height, and the border of that (docs/design/
//! tool-paths-forms.md, "By height"). A grid finds the borders; every point on
//! them comes from the skin itself, by halving.

use super::skin::Over;
use crate::grid::parts;
use glam::DVec2;
use std::collections::BTreeMap;

/// The most nodes along one side.
const MOST: f64 = 400.0;

/// The lowest tips on a grid of nodes.
pub struct Tips<'a> {
    over: Over<'a>,
    lo: DVec2,
    /// From node to node; the last ones lie on the far sides.
    cell: DVec2,
    size: [usize; 2],
    tips: Vec<f64>,
}

/// A border with what is free on its left. Where the grid ends it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    pub points: Vec<DVec2>,
    pub closed: bool,
}

/// An edge of the grid by its lower node, and whether it goes up.
type Edge = (i64, i64, bool);

struct Crossing {
    at: DVec2,
    /// On the rim of the grid: no wall is there.
    rim: bool,
}

impl<'a> Tips<'a> {
    pub fn new(over: Over<'a>, lo: DVec2, hi: DVec2, cell: f64) -> Tips<'a> {
        let span = (hi - lo).max(DVec2::splat(1e-6));
        let (cells, cell) = parts(span, cell, MOST);
        let size = cells.map(|n| n + 1);
        let at = |i: usize, j: usize| lo + DVec2::new(i as f64, j as f64) * cell;
        let all = (0..size[1]).flat_map(|j| (0..size[0]).map(move |i| (i, j)));
        let tips = all.map(|(i, j)| over.tip(at(i, j))).collect();
        Tips {
            over,
            lo,
            cell,
            size,
            tips,
        }
    }

    /// The shorter way from node to node.
    pub fn cell(&self) -> f64 {
        self.cell.min_element()
    }

    fn place(&self, i: i64, j: i64) -> DVec2 {
        self.lo + DVec2::new(i as f64, j as f64) * self.cell
    }

    fn tip(&self, i: i64, j: i64) -> f64 {
        let on = |v: i64, n: usize| (0..n as i64).contains(&v);
        match on(i, self.size[0]) && on(j, self.size[1]) {
            true => self.tips[j as usize * self.size[0] + i as usize],
            false => f64::INFINITY,
        }
    }

    /// The highest of the lowest tips: above it the tool is free everywhere.
    pub fn highest(&self) -> f64 {
        self.tips.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    fn crossing(&self, (i, j, up): Edge, z: f64) -> Crossing {
        let (a, b) = ((i, j), if up { (i, j + 1) } else { (i + 1, j) });
        let inside_first = self.tip(a.0, a.1) <= z;
        let (inside, outside) = if inside_first { (a, b) } else { (b, a) };
        let (p, q) = (
            self.place(inside.0, inside.1),
            self.place(outside.0, outside.1),
        );
        if self.tip(outside.0, outside.1).is_infinite() {
            return Crossing { at: p, rim: true };
        }
        Crossing {
            at: self.last_free(p, q, z),
            rim: false,
        }
    }

    /// From `p`, which is free, towards `q`, which is not: the last free place.
    fn last_free(&self, mut p: DVec2, mut q: DVec2, z: f64) -> DVec2 {
        for _ in 0..40 {
            let m = 0.5 * (p + q);
            match self.over.tip(m) <= z {
                true => p = m,
                false => q = m,
            }
        }
        p
    }

    /// Adds points between `p` and `q` until the border is no farther than
    /// `sag` from the lines between them.
    fn between(&self, p: DVec2, q: DVec2, z: f64, sag: f64, deep: usize, out: &mut Vec<DVec2>) {
        let long = p.distance(q);
        if deep == 0 || long <= sag {
            return;
        }
        let m = 0.5 * (p + q);
        let free = (q - p).perp() / long;
        let far = 0.75 * long;
        let found = if self.over.tip(m) <= z {
            let beyond = m - free * far;
            (self.over.tip(beyond) > z).then(|| self.last_free(m, beyond, z))
        } else {
            let back = m + free * far;
            (self.over.tip(back) <= z).then(|| self.last_free(back, m, z))
        };
        let Some(c) = found.filter(|c| c.distance(m) > sag) else {
            return;
        };
        self.between(p, c, z, sag, deep - 1, out);
        out.push(c);
        self.between(c, q, z, sag, deep - 1, out);
    }

    /// The borders of the places at which the tip may be at `z`.
    pub fn borders(&self, z: f64, sag: f64) -> Vec<Border> {
        let mut next: BTreeMap<Edge, Edge> = BTreeMap::new();
        for j in -1..self.size[1] as i64 {
            for i in -1..self.size[0] as i64 {
                let nodes = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let free = nodes.map(|n| self.tip(n.0, n.1) <= z);
                let edges = [
                    (i, j, false),
                    (i + 1, j, true),
                    (i, j + 1, false),
                    (i, j, true),
                ];
                let enters = |k: usize| !free[k] && free[(k + 1) % 4];
                // Two free corners across: are they one field?
                let two = free[0] == free[2] && free[1] == free[3] && free[0] != free[1];
                let joined = two && self.over.tip(self.place(i, j) + 0.5 * self.cell) <= z;
                for k in (0..4).filter(|k| free[*k] && !free[(k + 1) % 4]) {
                    let turn = |n: usize| if joined { (k + n) % 4 } else { (k + 4 - n) % 4 };
                    if let Some(to) = (1..4).map(turn).find(|t| enters(*t)) {
                        next.insert(edges[k], edges[to]);
                    }
                }
            }
        }
        let mut out = Vec::new();
        while let Some(&from) = next.keys().next() {
            let mut ring = Vec::new();
            let mut at = from;
            while let Some(to) = next.remove(&at) {
                ring.push(self.crossing(at, z));
                at = to;
            }
            out.extend(self.fitted(&ring, z, sag));
        }
        out
    }

    /// A ring without what lies on the rim, its points close enough.
    fn fitted(&self, ring: &[Crossing], z: f64, sag: f64) -> Vec<Border> {
        let n = ring.len();
        let on_rim = |k: usize| ring[k % n].rim && ring[(k + 1) % n].rim;
        let start = (0..n).find(|k| on_rim(*k));
        let mut out: Vec<Border> = Vec::new();
        let first = start.map_or(0, |s| s + 1);
        let mut points: Vec<DVec2> = Vec::new();
        for k in first..first + n {
            if on_rim(k) {
                if points.len() > 1 {
                    out.push(Border {
                        points: std::mem::take(&mut points),
                        closed: false,
                    });
                }
                points.clear();
                continue;
            }
            let (p, q) = (ring[k % n].at, ring[(k + 1) % n].at);
            if points.is_empty() {
                points.push(p);
            }
            self.between(p, q, z, sag, 6, &mut points);
            if points.last().is_none_or(|l| l.distance(q) > 1e-9) {
                points.push(q);
            }
        }
        if points.len() > 1 {
            out.push(Border {
                points,
                closed: start.is_none(),
            });
        }
        out
    }
}
