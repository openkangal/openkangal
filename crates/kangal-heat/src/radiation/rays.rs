// SPDX-License-Identifier: AGPL-3.0-or-later
//! Is there something between two points? A tree of boxes over triangles.

use super::lambert::Triangle;
use crate::vec3::{cross, dot, sub, V3};

const LEAF: usize = 4;
/// A hit this near to an end of the line (part of it) is the face it starts
/// from or goes to.
const ENDS: f64 = 1e-6;

struct Node {
    low: V3,
    high: V3,
    /// Leaf: the first triangle. Branch: the second child; the first one
    /// follows its parent.
    at: usize,
    /// Triangles of a leaf, zero for a branch.
    count: usize,
}

pub(crate) struct Obstacles {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
}

fn middle(t: &Triangle, k: usize) -> f64 {
    t[0][k] + t[1][k] + t[2][k]
}

impl Obstacles {
    pub fn new(triangles: Vec<Triangle>) -> Obstacles {
        let mut out = Obstacles {
            nodes: Vec::new(),
            triangles,
        };
        if !out.triangles.is_empty() {
            out.split(0, out.triangles.len());
        }
        out
    }

    fn split(&mut self, start: usize, end: usize) {
        let own = &mut self.triangles[start..end];
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        let (mut first, mut last) = (low, high);
        for t in own.iter() {
            for k in 0..3 {
                for p in t {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
                first[k] = first[k].min(middle(t, k));
                last[k] = last[k].max(middle(t, k));
            }
        }
        let me = self.nodes.len();
        let count = end - start;
        self.nodes.push(Node {
            low,
            high,
            at: start,
            count,
        });
        if count <= LEAF {
            return;
        }
        let long = |k: usize| last[k] - first[k];
        let axis = (1..3).fold(0, |a, k| if long(k) > long(a) { k } else { a });
        own.select_nth_unstable_by(count / 2, |a, b| {
            middle(a, axis).total_cmp(&middle(b, axis))
        });
        let half = start + count / 2;
        self.split(start, half);
        let second = self.nodes.len();
        self.split(half, end);
        self.nodes[me].at = second;
        self.nodes[me].count = 0;
    }

    /// Does anything cross the line from `a` to `b`, its ends left out?
    pub fn between(&self, a: V3, b: V3) -> bool {
        let way = sub(b, a);
        let mut stack = [0usize; 64];
        let mut top = usize::from(!self.nodes.is_empty());
        while top > 0 {
            top -= 1;
            let me = stack[top];
            let node = &self.nodes[me];
            if !crosses(node, a, way) {
                continue;
            }
            if node.count == 0 {
                stack[top] = node.at;
                stack[top + 1] = me + 1;
                top += 2;
                continue;
            }
            let own = &self.triangles[node.at..node.at + node.count];
            if own.iter().any(|t| hits(t, a, way)) {
                return true;
            }
        }
        false
    }
}

fn crosses(node: &Node, a: V3, way: V3) -> bool {
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for k in 0..3 {
        if way[k] == 0.0 {
            if a[k] < node.low[k] || a[k] > node.high[k] {
                return false;
            }
            continue;
        }
        let (p, q) = (
            (node.low[k] - a[k]) / way[k],
            (node.high[k] - a[k]) / way[k],
        );
        from = from.max(p.min(q));
        to = to.min(p.max(q));
    }
    // A flat box may be missed by rounding.
    from <= to + 1e-12
}

fn hits(t: &Triangle, a: V3, way: V3) -> bool {
    let (u, v) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(way, v);
    let det = dot(u, p);
    if det == 0.0 {
        return false;
    }
    let s = sub(a, t[0]);
    let first = dot(s, p) / det;
    let q = cross(s, u);
    let second = dot(way, q) / det;
    let at = dot(v, q) / det;
    first >= 0.0 && second >= 0.0 && first + second <= 1.0 && at > ENDS && at < 1.0 - ENDS
}
