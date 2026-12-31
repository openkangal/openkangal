// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boxes within boxes about the triangles, so that a ray looks at few of them
//! (T. Kay, J. Kajiya, Ray Tracing Complex Scenes, 1986), and the triangle a
//! ray goes through (T. Möller, B. Trumbore, 1997).

use crate::surface::Ray;
use glam::DVec3;

/// So many triangles stay together.
const TOGETHER: usize = 4;

#[derive(Clone, Debug)]
struct Node {
    low: DVec3,
    high: DVec3,
    /// Its triangles in the order; a node without any has two nodes below.
    first: usize,
    count: usize,
    /// The second node below; the first one is the next in the list.
    other: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

/// Where a ray goes through a triangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hit {
    pub(crate) triangle: usize,
    pub(crate) far: f64,
    /// Its share of the second and the third corner.
    pub(crate) shares: [f64; 2],
}

/// Where `ray` goes through the triangle, and its shares of the corners.
fn through(ray: &Ray, [a, b, c]: &[DVec3; 3]) -> Option<(f64, [f64; 2])> {
    let (ab, ac) = (*b - *a, *c - *a);
    let p = ray.along.cross(ac);
    let det = ab.dot(p);
    if det == 0.0 {
        return None;
    }
    let from = ray.at - *a;
    let u = from.dot(p) / det;
    let q = from.cross(ab);
    let v = ray.along.dot(q) / det;
    // A hair over the edge, so that nothing slips between two triangles.
    const EDGE: f64 = 1e-10;
    let inside = u >= -EDGE && v >= -EDGE && u + v <= 1.0 + EDGE;
    let far = ac.dot(q) / det;
    (inside && far.is_finite()).then_some((far, [u, v]))
}

/// Between which distances `ray` is in the box of `node`; the first is the
/// larger one when it goes past. `inverse`: one over its direction.
fn between(node: &Node, ray: &Ray, inverse: DVec3) -> (f64, f64) {
    let (a, b) = (
        (node.low - ray.at) * inverse,
        (node.high - ray.at) * inverse,
    );
    let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
    for (a, b) in a.to_array().into_iter().zip(b.to_array()) {
        // No number: the ray runs within a side of the box, so these two
        // sides do not bound it.
        if !(a.is_nan() || b.is_nan()) {
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
    }
    (near, far)
}

impl Tree {
    pub(crate) fn new(triangles: &[[DVec3; 3]]) -> Tree {
        let middles: Vec<DVec3> = triangles.iter().map(|[a, b, c]| *a + *b + *c).collect();
        let mut tree = Tree {
            nodes: Vec::new(),
            order: (0..triangles.len() as u32).collect(),
        };
        if !triangles.is_empty() {
            tree.part(triangles, &middles, 0, triangles.len());
        }
        tree
    }

    /// Adds the node of `order[first..end]` with everything below it.
    fn part(&mut self, all: &[[DVec3; 3]], middles: &[DVec3], first: usize, end: usize) {
        let own = &self.order[first..end];
        let corners = own.iter().flat_map(|t| all[*t as usize]);
        let (low, high) = corners.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(low, high), p| {
            (low.min(p), high.max(p))
        });
        let at = self.nodes.len();
        self.nodes.push(Node {
            low,
            high,
            first,
            count: end - first,
            other: 0,
        });
        if end - first <= TOGETHER {
            return;
        }
        let places = own.iter().map(|t| middles[*t as usize]);
        let (least, most) = places
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(low, high), p| {
                (low.min(p), high.max(p))
            });
        let wide = most - least;
        let axis = if wide.x >= wide.y && wide.x >= wide.z {
            0
        } else if wide.y >= wide.z {
            1
        } else {
            2
        };
        let half = (first + end) / 2;
        let place = |t: &u32| middles[*t as usize][axis];
        self.order[first..end]
            .select_nth_unstable_by(half - first, |a, b| place(a).total_cmp(&place(b)));
        self.nodes[at].count = 0;
        self.part(all, middles, first, half);
        self.nodes[at].other = self.nodes.len();
        self.part(all, middles, half, end);
    }

    /// The nearest triangle `ray` goes through between `from` and `to` that
    /// `take` accepts by its number.
    pub(crate) fn first(
        &self,
        all: &[[DVec3; 3]],
        ray: &Ray,
        [from, to]: [f64; 2],
        take: &dyn Fn(usize) -> bool,
    ) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut nearest = to;
        let inverse = ray.along.recip();
        let mut open = if self.nodes.is_empty() {
            Vec::new()
        } else {
            vec![0]
        };
        while let Some(at) = open.pop() {
            let node = &self.nodes[at];
            let (near, far) = between(node, ray, inverse);
            if near > far * (1.0 + 1e-12) + 1e-9 || far < from - 1e-9 || near > nearest + 1e-9 {
                continue;
            }
            if node.count == 0 {
                open.push(node.other);
                open.push(at + 1);
                continue;
            }
            for t in &self.order[node.first..node.first + node.count] {
                let t = *t as usize;
                let Some((far, shares)) = through(ray, &all[t]) else {
                    continue;
                };
                if far >= from && far <= nearest && take(t) {
                    nearest = far;
                    best = Some(Hit {
                        triangle: t,
                        far,
                        shares,
                    });
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    /// The tree finds what looking at every triangle finds.
    #[test]
    fn the_nearest_triangle_is_found() {
        let mut chance = Random::new(3);
        let mut point =
            |size: f64| DVec3::new(chance.either(), chance.either(), chance.either()) * size;
        let all: Vec<[DVec3; 3]> = (0..300)
            .map(|_| {
                let at = point(10.0);
                [at, at + point(2.0), at + point(2.0)]
            })
            .collect();
        let tree = Tree::new(&all);
        let mut met = 0;
        for _ in 0..400 {
            let ray = Ray::new(point(12.0), point(1.0));
            let odd = |t: usize| t % 2 == 1;
            let slow = (all.iter().enumerate())
                .filter(|(t, _)| odd(*t))
                .filter_map(|(t, c)| Some((through(&ray, c)?.0, t)))
                .filter(|(far, _)| *far >= 0.0)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let quick = tree.first(&all, &ray, [0.0, f64::INFINITY], &odd);
            assert_eq!(quick.map(|h| h.triangle), slow.map(|s| s.1));
            met += usize::from(quick.is_some());
        }
        assert!(met > 20, "{met}");
    }

    #[test]
    fn a_ray_along_an_axis_and_a_side_is_no_trouble() {
        let flat = [[DVec3::ZERO, DVec3::X, DVec3::Y]];
        let tree = Tree::new(&flat);
        let ray = Ray::new(DVec3::new(0.0, 0.0, 5.0), DVec3::NEG_Z);
        let hit = tree.first(&flat, &ray, [0.0, 10.0], &|_| true).unwrap();
        assert!((hit.far - 5.0).abs() < 1e-12);
    }

    /// Rays straight down through the lines of a net of squares, where the
    /// boxes meet: none slips through.
    #[test]
    fn no_ray_slips_between_the_boxes_of_a_flat_net() {
        let at = |i: usize, k: usize| DVec3::new(i as f64, k as f64, 0.0);
        let square = |n: usize| {
            let (i, k) = (n / 8, n % 8);
            let (a, b, c, d) = (at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1));
            [[a, b, c], [a, c, d]]
        };
        let all: Vec<[DVec3; 3]> = (0..64).flat_map(square).collect();
        let tree = Tree::new(&all);
        for i in 0..=16 {
            for k in 0..=16 {
                let from = DVec3::new(0.5 * i as f64, 0.5 * k as f64, 5.0);
                for along in [DVec3::NEG_Z, DVec3::new(0.0, -0.0, -1.0)] {
                    let ray = Ray::new(from, along);
                    let hit = tree.first(&all, &ray, [0.0, 10.0], &|_| true);
                    assert!(hit.is_some_and(|h| (h.far - 5.0).abs() < 1e-12), "{from}");
                }
            }
        }
    }
}
