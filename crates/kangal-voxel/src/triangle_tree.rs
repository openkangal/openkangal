// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tree of boxes over triangles (docs/design/voxel-grid.md, *From a mesh*):
//! the distance to the nearest one, and the winding number of all of them.
//!
//! The winding number of a point is the solid angle the triangles fill as
//! seen from it, over the full sphere: 1 inside, 0 outside, and between
//! them near an opening. Triangles far away are taken together as one
//! small patch (Barill et al., "Fast winding numbers for soups and
//! clouds", 2018).

use glam::DVec3;
use std::f64::consts::PI;

/// The corners, counter-clockwise seen from outside.
pub type Triangle = [DVec3; 3];

/// Triangles in a leaf at most.
const LEAF: usize = 4;
/// So many radii away a branch counts as one patch.
const FAR: f64 = 2.5;

#[derive(Clone, Copy, Debug)]
struct Node {
    lo: DVec3,
    hi: DVec3,
    /// The middle of its triangles, weighted by area.
    middle: DVec3,
    /// The sum of their normals times their areas.
    normal: DVec3,
    /// From `middle` to the farthest corner of a triangle.
    radius: f64,
    /// A leaf's triangles `from..from + count`; else `count` is 0 and the
    /// children are the next node and `from`.
    from: u32,
    count: u32,
}

#[derive(Clone, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
    /// The place of each in the list the tree was made of.
    places: Vec<u32>,
}

/// The place on the triangles nearest to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearest {
    pub at: DVec3,
    pub distance: f64,
    /// The unit normal of the triangle; zero when it has no area.
    pub normal: DVec3,
    /// Its place in the list the tree was made of.
    pub triangle: usize,
}

/// The normal of `t` as long as its area.
pub fn area_normal(t: &Triangle) -> DVec3 {
    0.5 * (t[1] - t[0]).cross(t[2] - t[0])
}

fn middle(t: &Triangle) -> DVec3 {
    (t[0] + t[1] + t[2]) / 3.0
}

impl Tree {
    pub fn new(triangles: Vec<Triangle>) -> Tree {
        let mut nodes = Vec::with_capacity(triangles.len());
        let mut numbered: Vec<(Triangle, u32)> = triangles.into_iter().zip(0..).collect();
        if !numbered.is_empty() {
            let n = numbered.len();
            build(&mut nodes, &mut numbered, 0, n);
        }
        let (triangles, places) = numbered.into_iter().unzip();
        Tree {
            nodes,
            triangles,
            places,
        }
    }

    /// In an order of its own.
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// The distance from `p` to the nearest triangle, or `most` when none
    /// is nearer.
    pub fn distance(&self, p: DVec3, most: f64) -> f64 {
        self.search(p, most).0.sqrt()
    }

    /// The nearest place no farther than `most`.
    pub fn nearest(&self, p: DVec3, most: f64) -> Option<Nearest> {
        let (_, found) = self.search(p, most);
        let found = found?;
        let t = &self.triangles[found];
        let at = nearest(t, p);
        Some(Nearest {
            at,
            distance: at.distance(p),
            normal: area_normal(t).normalize_or_zero(),
            triangle: self.places[found] as usize,
        })
    }

    /// The square of the least distance, and the triangle that has it.
    fn search(&self, p: DVec3, most: f64) -> (f64, Option<usize>) {
        let mut best = (most * most, None);
        if self.nodes.is_empty() {
            return best;
        }
        let away = |n: usize| {
            let n = &self.nodes[n];
            (p - p.clamp(n.lo, n.hi)).length_squared()
        };
        let mut stack = Vec::with_capacity(48);
        stack.push((0usize, away(0)));
        while let Some((at, far)) = stack.pop() {
            if far >= best.0 {
                continue;
            }
            let node = &self.nodes[at];
            if node.count > 0 {
                let from = node.from as usize;
                for k in from..from + node.count as usize {
                    let d = (p - nearest(&self.triangles[k], p)).length_squared();
                    if d < best.0 {
                        best = (d, Some(k));
                    }
                }
                continue;
            }
            let (a, b) = (at + 1, node.from as usize);
            let (da, db) = (away(a), away(b));
            // The nearer one on top.
            if da <= db {
                stack.extend([(b, db), (a, da)]);
            } else {
                stack.extend([(a, da), (b, db)]);
            }
        }
        best
    }

    /// How often the triangles go round `p`: 1 inside of a closed mesh, 0
    /// outside.
    pub fn winding(&self, p: DVec3) -> f64 {
        if self.nodes.is_empty() {
            return 0.0;
        }
        let mut angle = 0.0;
        let mut stack = Vec::with_capacity(48);
        stack.push(0usize);
        while let Some(at) = stack.pop() {
            let node = &self.nodes[at];
            let to = node.middle - p;
            let far = to.length();
            let cube = far * far * far;
            if far > FAR * node.radius && cube.is_normal() {
                angle += node.normal.dot(to) / cube;
            } else if node.count > 0 {
                let from = node.from as usize;
                let own = &self.triangles[from..from + node.count as usize];
                angle += own.iter().map(|t| solid_angle(t, p)).sum::<f64>();
            } else {
                stack.extend([node.from as usize, at + 1]);
            }
        }
        angle / (4.0 * PI)
    }
}

/// Writes the nodes over `triangles[from..to]`, sorted into halves along
/// the longest side.
fn build(nodes: &mut Vec<Node>, triangles: &mut [(Triangle, u32)], from: usize, to: usize) {
    let own = &mut triangles[from..to];
    let (mut lo, mut hi) = (own[0].0[0], own[0].0[0]);
    let (mut area, mut normal, mut sum) = (0.0, DVec3::ZERO, DVec3::ZERO);
    let (mut first, mut last) = (middle(&own[0].0), middle(&own[0].0));
    for (t, _) in own.iter() {
        for p in t {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
        let (n, m) = (area_normal(t), middle(t));
        first = first.min(m);
        last = last.max(m);
        area += n.length();
        normal += n;
        sum += n.length() * m;
    }
    let centre = if area > 0.0 {
        sum / area
    } else {
        0.5 * (lo + hi)
    };
    let reach = (own.iter().flat_map(|t| &t.0)).map(|p| p.distance_squared(centre));
    let at = nodes.len();
    nodes.push(Node {
        lo,
        hi,
        middle: centre,
        normal,
        radius: reach.fold(0.0, f64::max).sqrt(),
        from: from as u32,
        count: (to - from) as u32,
    });
    if to - from <= LEAF {
        return;
    }
    let side = last - first;
    let axis = if side.x >= side.y && side.x >= side.z {
        0
    } else if side.y >= side.z {
        1
    } else {
        2
    };
    let half = (to - from) / 2;
    own.select_nth_unstable_by(half, |a, b| {
        middle(&a.0)[axis].total_cmp(&middle(&b.0)[axis])
    });
    build(nodes, triangles, from, from + half);
    let second = nodes.len() as u32;
    build(nodes, triangles, from + half, to);
    nodes[at].from = second;
    nodes[at].count = 0;
}

/// The solid angle of `t` seen from `p`, positive from behind.
fn solid_angle(t: &Triangle, p: DVec3) -> f64 {
    let [a, b, c] = t.map(|q| q - p);
    let (la, lb, lc) = (a.length(), b.length(), c.length());
    let over = a.dot(b.cross(c));
    let under = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
    2.0 * over.atan2(under)
}

/// The point of `t` nearest to `p`.
pub fn nearest(t: &Triangle, p: DVec3) -> DVec3 {
    let [a, b, c] = *t;
    let n = (b - a).cross(c - a);
    let size = n.length_squared();
    if size.is_normal() {
        // Over the triangle itself: on the inner side of every edge.
        let inner = |u: DVec3, v: DVec3| (v - u).cross(p - u).dot(n) >= 0.0;
        if inner(a, b) && inner(b, c) && inner(c, a) {
            return p - n * ((p - a).dot(n) / size);
        }
    }
    let on = |u: DVec3, v: DVec3| {
        let d = v - u;
        let l = d.length_squared();
        let s = if l > 0.0 { (p - u).dot(d) / l } else { 0.0 };
        u + d * s.clamp(0.0, 1.0)
    };
    let mut best = on(a, b);
    for q in [on(b, c), on(c, a)] {
        if p.distance_squared(q) < p.distance_squared(best) {
            best = q;
        }
    }
    best
}
