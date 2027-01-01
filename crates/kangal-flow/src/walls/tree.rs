// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tree of boxes over triangles, to find the nearest one.

use glam::DVec3;

const LEAF: usize = 4;
/// Boxes that wait at most: one for each level, and each level halves the items.
const WAIT: usize = 64;

/// Low and high corner.
pub(crate) type Bounds = (DVec3, DVec3);

struct Node {
    low: DVec3,
    high: DVec3,
    /// Leaf: the first item. Branch: the second child; the first one follows
    /// its parent.
    at: u32,
    /// Items of a leaf; zero for a branch.
    count: u32,
}

pub(crate) struct Tree {
    nodes: Vec<Node>,
    items: Vec<u32>,
}

impl Tree {
    /// `boxes`: one for each item.
    pub fn new(boxes: &[Bounds]) -> Tree {
        let mut t = Tree {
            nodes: Vec::with_capacity(boxes.len()),
            items: (0..boxes.len() as u32).collect(),
        };
        if !boxes.is_empty() {
            t.split(boxes, 0, boxes.len());
        }
        t
    }

    fn split(&mut self, boxes: &[Bounds], start: usize, end: usize) {
        let items = &mut self.items[start..end];
        let around = |f: &dyn Fn(&Bounds) -> Bounds, items: &[u32]| {
            (items.iter().map(|i| f(&boxes[*i as usize])))
                .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |a, b| {
                    (a.0.min(b.0), a.1.max(b.1))
                })
        };
        let (low, high) = around(&|b| *b, items);
        let middle = |b: &Bounds| (b.0 + b.1) * 0.5;
        let (a, b) = around(&|x| (middle(x), middle(x)), items);
        let me = self.nodes.len();
        let count = end - start;
        self.nodes.push(Node {
            low,
            high,
            at: start as u32,
            count: count as u32,
        });
        if count <= LEAF {
            return;
        }
        let size = b - a;
        let axis = (0..3)
            .max_by(|&i, &j| size[i].total_cmp(&size[j]))
            .unwrap_or(0);
        items.select_nth_unstable_by(count / 2, |&i, &j| {
            let of = |i: u32| middle(&boxes[i as usize])[axis];
            of(i).total_cmp(&of(j)).then(i.cmp(&j))
        });
        self.split(boxes, start, start + count / 2);
        self.nodes[me].count = 0;
        self.nodes[me].at = self.nodes.len() as u32;
        self.split(boxes, start + count / 2, end);
    }

    /// Calls `look` for items in the order of growing boxes; it gives the
    /// square of the distance beyond which nothing is of interest any more.
    pub fn nearest(&self, p: DVec3, mut look: impl FnMut(u32) -> f64) {
        let far = |n: &Node| (p - p.clamp(n.low, n.high)).length_squared();
        let mut best = f64::INFINITY;
        // Not a list of its own for every question: there are millions of them.
        let mut stack = [(0u32, 0.0); WAIT];
        stack[0].1 = self.nodes.first().map_or(f64::INFINITY, far);
        let mut waiting = 1;
        while waiting > 0 {
            waiting -= 1;
            let (at, away) = stack[waiting];
            if away >= best {
                continue;
            }
            let n = &self.nodes[at as usize];
            if n.count > 0 {
                let items = &self.items[n.at as usize..(n.at + n.count) as usize];
                items.iter().for_each(|i| best = best.min(look(*i)));
                continue;
            }
            let one = (at + 1, far(&self.nodes[at as usize + 1]));
            let two = (n.at, far(&self.nodes[n.at as usize]));
            let (near, other) = if one.1 <= two.1 {
                (one, two)
            } else {
                (two, one)
            };
            stack[waiting] = other;
            stack[waiting + 1] = near;
            waiting += 2;
        }
    }
}
