// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces and edges of a solid by the distance of their boxes from a
//! point, nearest first (docs/design/large-documents.md, "Distance to a
//! solid"). A tree over the boxes gives them one at a time, so a query that
//! ends after the first few pays for these and not for the whole solid.

use crate::intersect::Aabb;
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Items to a leaf.
const LEAF: usize = 4;

struct Node {
    bx: Aabb,
    /// Leaf: `items[from..to]`. Inner: the children `from` and `to`.
    from: usize,
    to: usize,
    leaf: bool,
}

/// A tree over boxes.
pub(super) struct Boxes {
    nodes: Vec<Node>,
    items: Vec<(usize, Aabb)>,
}

fn join(a: Aabb, b: Aabb) -> Aabb {
    Aabb::new(a.min.min(b.min), a.max.max(b.max))
}

impl Boxes {
    pub(super) fn new(boxes: impl Iterator<Item = Aabb>) -> Boxes {
        let mut t = Boxes {
            nodes: Vec::new(),
            items: boxes.enumerate().collect(),
        };
        if !t.items.is_empty() {
            t.split(0, t.items.len());
        }
        t
    }

    /// Makes the node of `items[from..to]` (halved at the middle of the box
    /// centres along the longest side); its index.
    fn split(&mut self, from: usize, to: usize) -> usize {
        let part = &mut self.items[from..to];
        let bx = part.iter().map(|i| i.1).reduce(join).expect("not empty");
        let at = self.nodes.len();
        self.nodes.push(Node {
            bx,
            from,
            to,
            leaf: true,
        });
        if part.len() > LEAF {
            let size = bx.max - bx.min;
            let axis = (0..3).fold(0, |a, k| if size[k] > size[a] { k } else { a });
            let half = part.len() / 2;
            part.sort_by(|a, b| {
                a.1.center()[axis]
                    .total_cmp(&b.1.center()[axis])
                    .then(a.0.cmp(&b.0))
            });
            let a = self.split(from, from + half);
            let b = self.split(from + half, to);
            let n = &mut self.nodes[at];
            (n.from, n.to, n.leaf) = (a, b, false);
        }
        at
    }

    /// The items by `(distance of the box from p, index)`, smallest first.
    pub(super) fn by_distance(&self, p: DVec3) -> ByDistance<'_> {
        let mut heap = BinaryHeap::with_capacity(32);
        if let Some(root) = self.nodes.first() {
            heap.push(Entry {
                lower: root.bx.distance(p),
                item: false,
                index: 0,
            });
        }
        ByDistance {
            tree: self,
            p,
            heap,
        }
    }
}

struct Entry {
    lower: f64,
    item: bool,
    index: usize,
}

impl Ord for Entry {
    /// The heap gives the greatest: the nearest first, a node before the
    /// items at its distance (it may hold one with a smaller index).
    fn cmp(&self, o: &Self) -> Ordering {
        o.lower
            .total_cmp(&self.lower)
            .then(o.item.cmp(&self.item))
            .then(o.index.cmp(&self.index))
    }
}

impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Entry {}

pub(super) struct ByDistance<'a> {
    tree: &'a Boxes,
    p: DVec3,
    heap: BinaryHeap<Entry>,
}

impl Iterator for ByDistance<'_> {
    type Item = (f64, usize);

    fn next(&mut self) -> Option<(f64, usize)> {
        loop {
            let e = self.heap.pop()?;
            if e.item {
                return Some((e.lower, e.index));
            }
            let n = &self.tree.nodes[e.index];
            if n.leaf {
                self.heap
                    .extend(self.tree.items[n.from..n.to].iter().map(|(i, b)| Entry {
                        lower: b.distance(self.p),
                        item: true,
                        index: *i,
                    }));
            } else {
                self.heap.extend([n.from, n.to].map(|k| Entry {
                    lower: self.tree.nodes[k].bx.distance(self.p),
                    item: false,
                    index: k,
                }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_is_that_of_a_full_sort() {
        // Boxes on a grid, many at equal distances.
        let boxes: Vec<Aabb> = (0..125)
            .map(|k| {
                let at = DVec3::new((k % 5) as f64, (k / 5 % 5) as f64, (k / 25) as f64);
                Aabb::new(at * 2.0, at * 2.0 + DVec3::new(1.0, 1.0, 3.0))
            })
            .collect();
        let tree = Boxes::new(boxes.iter().copied());
        for p in [
            DVec3::ZERO,
            DVec3::new(4.5, 4.5, 4.5),
            DVec3::new(20.0, -3.0, 1.0),
        ] {
            let mut want: Vec<(f64, usize)> = boxes
                .iter()
                .enumerate()
                .map(|(i, b)| (b.distance(p), i))
                .collect();
            want.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            assert_eq!(tree.by_distance(p).collect::<Vec<_>>(), want);
        }
    }
}
