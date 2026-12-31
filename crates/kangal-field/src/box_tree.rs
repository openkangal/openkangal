// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree of boxes over numbered items, for finding the items at a point and
//! the item nearest to it. See docs/design/field-exchange.md.

use crate::shape::Aabb;

const LEAF: usize = 4;

struct Node {
    bounds: Aabb,
    /// Leaf: first item. Branch: the second child; the first child follows
    /// its parent.
    at: u32,
    /// Number of items of a leaf, zero for a branch.
    count: u32,
}

pub(crate) struct BoxTree {
    nodes: Vec<Node>,
    items: Vec<u32>,
    boxes: Vec<Aabb>,
}

impl BoxTree {
    pub fn new(boxes: Vec<Aabb>) -> BoxTree {
        let mut tree = BoxTree {
            nodes: Vec::with_capacity(boxes.len()),
            items: (0..boxes.len() as u32).collect(),
            boxes,
        };
        if !tree.boxes.is_empty() {
            tree.split(0, tree.items.len());
        }
        tree
    }

    /// Bounds of everything; empty when there are no items.
    pub fn bounds(&self) -> Aabb {
        self.nodes.first().map_or(Aabb::EMPTY, |n| n.bounds)
    }

    fn split(&mut self, start: usize, end: usize) {
        let mut bounds = Aabb::EMPTY;
        let mut centres = Aabb::EMPTY;
        let centre = |b: &Aabb| std::array::from_fn(|k| 0.5 * (b.lo[k] + b.hi[k]));
        for &i in &self.items[start..end] {
            let b = &self.boxes[i as usize];
            bounds.join(b);
            centres.add(centre(b));
        }
        let me = self.nodes.len();
        let count = end - start;
        self.nodes.push(Node {
            bounds,
            at: start as u32,
            count: count as u32,
        });
        if count <= LEAF {
            return;
        }
        let extent = |k: usize| centres.hi[k] - centres.lo[k];
        let axis = (1..3).fold(0, |a, k| if extent(k) > extent(a) { k } else { a });
        let boxes = &self.boxes;
        // Item numbers break ties, so the tree depends on its input only.
        self.items[start..end].select_nth_unstable_by(count / 2, |&a, &b| {
            let (p, q): ([f64; 3], [f64; 3]) =
                (centre(&boxes[a as usize]), centre(&boxes[b as usize]));
            p[axis].total_cmp(&q[axis]).then(a.cmp(&b))
        });
        let middle = start + count / 2;
        self.split(start, middle);
        let second = self.nodes.len() as u32;
        self.split(middle, end);
        self.nodes[me].at = second;
        self.nodes[me].count = 0;
    }

    /// Call `visit` for every item whose box, grown by `pad`, holds `p`.
    pub fn at_point(&self, p: [f64; 3], pad: f64, mut visit: impl FnMut(u32)) {
        let mut stack: Vec<u32> = Vec::with_capacity(32);
        if !self.nodes.is_empty() {
            stack.push(0);
        }
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if !node.bounds.contains(p, pad) {
                continue;
            }
            if node.count == 0 {
                stack.push(node.at);
                stack.push(n + 1);
                continue;
            }
            for &i in &self.items[node.at as usize..(node.at + node.count) as usize] {
                if self.boxes[i as usize].contains(p, pad) {
                    visit(i);
                }
            }
        }
    }

    /// The item with the smallest `distance(item)` from `p` and that
    /// distance; the lowest number wins a tie.
    pub fn nearest(&self, p: [f64; 3], mut distance: impl FnMut(u32) -> f64) -> Option<(u32, f64)> {
        let mut best: Option<(u32, f64)> = None;
        let mut stack: Vec<u32> = Vec::with_capacity(32);
        if !self.nodes.is_empty() {
            stack.push(0);
        }
        let too_far = |best: &Option<(u32, f64)>, b: &Aabb| {
            best.is_some_and(|(_, d)| b.distance2(p) > d * d * (1.0 + 1e-12))
        };
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if too_far(&best, &node.bounds) {
                continue;
            }
            if node.count == 0 {
                let (a, b) = (n + 1, node.at);
                let d = |c: u32| self.nodes[c as usize].bounds.distance2(p);
                // The nearer child is looked at first.
                if d(a) <= d(b) {
                    stack.extend([b, a]);
                } else {
                    stack.extend([a, b]);
                }
                continue;
            }
            for &i in &self.items[node.at as usize..(node.at + node.count) as usize] {
                if too_far(&best, &self.boxes[i as usize]) {
                    continue;
                }
                let d = distance(i);
                if best.is_none_or(|(j, b)| d < b || (d == b && i < j)) {
                    best = Some((i, d));
                }
            }
        }
        best
    }
}
