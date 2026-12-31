// SPDX-License-Identifier: AGPL-3.0-or-later
//! Size sources: a shape with an element size that grows away from it, and
//! a tree that finds the smallest size at a point without asking every
//! source.
//!
//! Design: `docs/design/mesh-sizing.md`.

use crate::predicates::point_triangle_distance;
use glam::DVec3;
use kangal_geom::geom::Frame;

/// Where a source holds its size. Solids are full: the distance of a point
/// inside is zero.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Shape {
    /// A triangle; a segment repeats a corner.
    Triangle([DVec3; 3]),
    Ball {
        center: DVec3,
        radius: f64,
    },
    /// From the origin of `frame` by `size` along its axes.
    Box {
        frame: Frame,
        size: DVec3,
    },
    /// Around `frame.z`, from its origin up to `height`.
    Cylinder {
        frame: Frame,
        radius: f64,
        height: f64,
    },
}

/// Distance of `x` to the interval `[0, l]`.
fn outside(x: f64, l: f64) -> f64 {
    (-x).max(x - l).max(0.0)
}

impl Shape {
    pub fn distance(&self, p: DVec3) -> f64 {
        match self {
            Shape::Triangle(t) => point_triangle_distance(p, t[0], t[1], t[2]),
            Shape::Ball { center, radius } => (p.distance(*center) - radius).max(0.0),
            Shape::Box { frame, size } => {
                let d = p - frame.origin;
                DVec3::new(
                    outside(d.dot(frame.x), size.x),
                    outside(d.dot(frame.y), size.y),
                    outside(d.dot(frame.z), size.z),
                )
                .length()
            }
            Shape::Cylinder {
                frame,
                radius,
                height,
            } => {
                let d = p - frame.origin;
                let radial = d.dot(frame.x).hypot(d.dot(frame.y));
                (radial - radius)
                    .max(0.0)
                    .hypot(outside(d.dot(frame.z), *height))
            }
        }
    }

    /// An axis-aligned box around the shape.
    fn bounds(&self) -> (DVec3, DVec3) {
        match self {
            Shape::Triangle(t) => (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])),
            Shape::Ball { center, radius } => (
                *center - DVec3::splat(*radius),
                *center + DVec3::splat(*radius),
            ),
            Shape::Box { frame, size } => {
                let c =
                    frame.origin + (frame.x * size.x + frame.y * size.y + frame.z * size.z) * 0.5;
                let half =
                    (frame.x.abs() * size.x + frame.y.abs() * size.y + frame.z.abs() * size.z)
                        * 0.5;
                (c - half, c + half)
            }
            Shape::Cylinder {
                frame,
                radius,
                height,
            } => {
                let c = frame.origin + frame.z * (height * 0.5);
                let half =
                    (frame.x.abs() + frame.y.abs()) * *radius + frame.z.abs() * (height * 0.5);
                (c - half, c + half)
            }
        }
    }
}

/// The value `h + slope * distance`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Source {
    pub shape: Shape,
    pub h: f64,
    pub slope: f64,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: DVec3,
    hi: DVec3,
    /// Smallest `h` and `slope` below this node.
    h: f64,
    slope: f64,
    /// A leaf holds the sources `first..first + count`; an inner node
    /// (`count == 0`) has its children at the next index and at `first`.
    first: u32,
    count: u32,
}

const LEAF: usize = 4;

/// Sources in a tree of boxes. Call [`SourceTree::build`] after the last
/// [`SourceTree::push`].
#[derive(Clone, Debug, Default)]
pub(crate) struct SourceTree {
    sources: Vec<Source>,
    nodes: Vec<Node>,
}

impl SourceTree {
    pub fn push(&mut self, s: Source) {
        self.sources.push(s);
    }

    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    pub fn build(&mut self) {
        self.nodes.clear();
        if !self.sources.is_empty() {
            self.split(0, self.sources.len());
        }
    }

    fn split(&mut self, a: usize, b: usize) {
        let mut node = Node {
            lo: DVec3::splat(f64::INFINITY),
            hi: DVec3::splat(f64::NEG_INFINITY),
            h: f64::INFINITY,
            slope: f64::INFINITY,
            first: a as u32,
            count: (b - a) as u32,
        };
        for s in &self.sources[a..b] {
            let (lo, hi) = s.shape.bounds();
            node.lo = node.lo.min(lo);
            node.hi = node.hi.max(hi);
            node.h = node.h.min(s.h);
            node.slope = node.slope.min(s.slope);
        }
        let at = self.nodes.len();
        self.nodes.push(node);
        if b - a <= LEAF {
            return;
        }
        let ext = node.hi - node.lo;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };
        let key = |s: &Source| {
            let (lo, hi) = s.shape.bounds();
            lo[axis] + hi[axis]
        };
        let half = (b - a) / 2;
        self.sources[a..b].select_nth_unstable_by(half, |s, t| key(s).total_cmp(&key(t)));
        self.split(a, a + half);
        self.nodes[at].first = self.nodes.len() as u32;
        self.nodes[at].count = 0;
        self.split(a + half, b);
    }

    /// The smallest of `start` and the values of all sources at `p`.
    pub fn lowest(&self, p: DVec3, start: f64) -> f64 {
        let mut best = start;
        if self.nodes.is_empty() {
            return best;
        }
        // No source below the node can give less than this; a little is
        // taken off, so that rounding never hides a source.
        let bound = |n: &Node| {
            let d = (n.lo - p).max(p - n.hi).max(DVec3::ZERO).length();
            let v = n.h + n.slope * d;
            v - 1e-12 * v.abs()
        };
        // Halving keeps the depth below 32 for any count that fits `u32`.
        let mut stack = [(0u32, 0.0f64); 64];
        stack[0] = (0, bound(&self.nodes[0]));
        let mut len = 1;
        while len > 0 {
            len -= 1;
            let (i, b) = stack[len];
            if b >= best {
                continue;
            }
            let n = &self.nodes[i as usize];
            if n.count > 0 {
                let a = n.first as usize;
                for s in &self.sources[a..a + n.count as usize] {
                    if s.h < best {
                        best = best.min(s.h + s.slope * s.shape.distance(p));
                    }
                }
                continue;
            }
            let near = (i + 1, bound(&self.nodes[i as usize + 1]));
            let far = (n.first, bound(&self.nodes[n.first as usize]));
            // The lower bound is looked at first.
            let (near, far) = if near.1 <= far.1 {
                (near, far)
            } else {
                (far, near)
            };
            stack[len] = far;
            stack[len + 1] = near;
            len += 2;
        }
        best
    }
}

#[cfg(test)]
#[path = "sources_tests.rs"]
mod tests;
