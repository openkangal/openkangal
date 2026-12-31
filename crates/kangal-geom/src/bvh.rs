// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounding volume hierarchies for picking.
//!
//! A [`Bvh`] is a binary tree of axis-aligned boxes over a list of items
//! (triangles, segments, points). Queries walk only the boxes a ray passes
//! through, so picking costs about `log n` box tests instead of `n` item tests.
//! [`PickIndex`] holds one tree per kind of element of a tessellated shape.

use crate::geom::{ray_corners, Mesh, Ray};
use glam::{DVec3, Vec3};

/// Items per leaf. Small leaves mean more boxes but fewer exact item tests.
///
/// Decision: eight, and boxes of single numbers rounded outwards. With four
/// and whole numbers the tree of a bladed wheel of a million triangles took
/// two thirds as much room as the triangles themselves. A box only says what
/// to look at; the items are tested as they are.
const LEAF_SIZE: usize = 8;

/// The largest single number not above `x`, along each axis.
fn below(p: DVec3) -> Vec3 {
    let of = |x: f64| match x as f32 {
        s if f64::from(s) > x => s.next_down(),
        s => s,
    };
    Vec3::new(of(p.x), of(p.y), of(p.z))
}

/// The smallest one not below.
fn above(p: DVec3) -> Vec3 {
    -below(-p)
}

#[derive(Clone, Debug, Default)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Leaf: `items[start..start + count]`. Inner node: `count == 0`, children
    /// at `start` and `start + 1`.
    start: u32,
    count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    /// Item indices, ordered so every leaf owns a contiguous run.
    items: Vec<u32>,
}

impl Bvh {
    /// Builds the tree over items with these bounding boxes `(lo, hi)`.
    pub fn new(boxes: &[(DVec3, DVec3)]) -> Bvh {
        let mut bvh = Bvh {
            nodes: Vec::with_capacity(boxes.len().div_ceil(LEAF_SIZE) * 2),
            items: (0..boxes.len() as u32).collect(),
        };
        if boxes.is_empty() {
            return bvh;
        }
        bvh.nodes.push(Node::default());
        bvh.split(0, 0, boxes.len(), boxes);
        bvh.nodes.shrink_to_fit();
        bvh
    }

    /// Fills node `index` with items `items[from..to]`, splitting it in two at
    /// the median of the box centres along the longest axis.
    fn split(&mut self, index: usize, from: usize, to: usize, boxes: &[(DVec3, DVec3)]) {
        let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for &i in &self.items[from..to] {
            lo = lo.min(boxes[i as usize].0);
            hi = hi.max(boxes[i as usize].1);
        }
        self.nodes[index].lo = below(lo);
        self.nodes[index].hi = above(hi);
        if to - from <= LEAF_SIZE {
            self.nodes[index].start = from as u32;
            self.nodes[index].count = (to - from) as u32;
            return;
        }
        let size = hi - lo;
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        let centre = |i: &u32| {
            let (l, h) = boxes[*i as usize];
            (l[axis] + h[axis]) / 2.0
        };
        let mid = from + (to - from) / 2;
        self.items[from..to]
            .select_nth_unstable_by(mid - from, |a, b| centre(a).total_cmp(&centre(b)));
        let left = self.nodes.len();
        self.nodes.extend([Node::default(), Node::default()]);
        self.nodes[index].start = left as u32;
        self.nodes[index].count = 0;
        self.split(left, from, mid, boxes);
        self.split(left + 1, mid, to, boxes);
    }

    /// Calls `visit` with every item whose leaf box, grown by `radius(t)`,
    /// the ray passes through. `t` is the farthest distance from the ray origin
    /// to the box, so a radius that grows with distance (perspective) stays
    /// conservative. Returns the number of boxes tested.
    pub fn query(
        &self,
        ray: &Ray,
        radius: impl Fn(f64) -> f64,
        mut visit: impl FnMut(usize),
    ) -> usize {
        let mut tested = 0;
        let mut stack = Vec::with_capacity(64);
        if !self.nodes.is_empty() {
            stack.push(0usize);
        }
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            tested += 1;
            let (lo, hi) = (node.lo.as_dvec3(), node.hi.as_dvec3());
            let far = (lo - ray.origin)
                .abs()
                .max((hi - ray.origin).abs())
                .length();
            let r = radius(far);
            if !ray_hits_box(ray, lo - DVec3::splat(r), hi + DVec3::splat(r)) {
                continue;
            }
            let (start, count) = (node.start as usize, node.count as usize);
            if count > 0 {
                for &item in &self.items[start..start + count] {
                    visit(item as usize);
                }
            } else {
                stack.push(start);
                stack.push(start + 1);
            }
        }
        tested
    }
}

impl Bvh {
    /// Whether `hit` holds for an item whose leaf box the ray passes through
    /// before the distance `reach`. Stops at the first.
    pub fn any_before(&self, ray: &Ray, reach: f64, mut hit: impl FnMut(usize) -> bool) -> bool {
        let mut stack = Vec::with_capacity(64);
        if !self.nodes.is_empty() {
            stack.push(0usize);
        }
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            if !ray_hits_box_before(ray, reach, node.lo.as_dvec3(), node.hi.as_dvec3()) {
                continue;
            }
            let (start, count) = (node.start as usize, node.count as usize);
            if count > 0 {
                if self.items[start..start + count]
                    .iter()
                    .any(|&i| hit(i as usize))
                {
                    return true;
                }
            } else {
                stack.push(start);
                stack.push(start + 1);
            }
        }
        false
    }

    /// Candidates for the items whose boxes touch or overlap the box
    /// `(lo, hi)` (closed boxes: sharing a face or a corner counts), in
    /// increasing order: the order a loop over all items would visit them.
    /// Every such item is returned, and so may be others of the same leaf
    /// (the tree keeps no item boxes); callers test each pair themselves,
    /// as the full loop did.
    pub fn overlapping(&self, lo: DVec3, hi: DVec3) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = Vec::with_capacity(64);
        if !self.nodes.is_empty() {
            stack.push(0usize);
        }
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            // Pruned only when surely apart: a NaN bound compares false and
            // keeps the node (the pair test decides).
            if node.lo.as_dvec3().cmpgt(hi).any() || lo.cmpgt(node.hi.as_dvec3()).any() {
                continue;
            }
            let (start, count) = (node.start as usize, node.count as usize);
            if count > 0 {
                out.extend(self.items[start..start + count].iter().map(|&i| i as usize));
            } else {
                stack.push(start);
                stack.push(start + 1);
            }
        }
        out.sort_unstable();
        out
    }
}

/// Does the ray (a half-line) pass through the box? Slab test.
fn ray_hits_box(ray: &Ray, lo: DVec3, hi: DVec3) -> bool {
    ray_hits_box_before(ray, f64::INFINITY, lo, hi)
}

/// Does the piece of the ray up to the distance `reach` pass through the box?
fn ray_hits_box_before(ray: &Ray, reach: f64, lo: DVec3, hi: DVec3) -> bool {
    let (mut t0, mut t1) = (0.0f64, reach);
    for axis in 0..3 {
        let (o, d) = (ray.origin[axis], ray.dir[axis]);
        if d.abs() < 1e-300 {
            if o < lo[axis] || o > hi[axis] {
                return false;
            }
            continue;
        }
        let (a, b) = ((lo[axis] - o) / d, (hi[axis] - o) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Picking acceleration for one tessellated shape: trees over its triangles,
/// its edge segments and its vertices.
#[derive(Clone, Debug, Default)]
pub struct PickIndex {
    pub tris: Bvh,
    pub edges: Bvh,
    pub vertices: Bvh,
}

impl PickIndex {
    pub fn new(mesh: &Mesh, vertices: &[DVec3]) -> PickIndex {
        let tris: Vec<_> = mesh
            .tris
            .iter()
            .map(|t| {
                let [a, b, c] = t.p;
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let edges: Vec<_> = mesh
            .edges
            .iter()
            .map(|[a, b]| (a.min(*b), a.max(*b)))
            .collect();
        let points: Vec<_> = vertices.iter().map(|p| (*p, *p)).collect();
        PickIndex {
            tris: Bvh::new(&tris),
            edges: Bvh::new(&edges),
            vertices: Bvh::new(&points),
        }
    }

    /// Whether a triangle lies on the ray nearer than `reach`: what hides a
    /// point needs no nearest hit, so the search ends at the first.
    pub fn blocked(&self, mesh: &Mesh, ray: &Ray, reach: f64) -> bool {
        self.blocked_by(&|i| mesh.tris[i].p, ray, reach)
    }

    /// [`Self::blocked`] by triangles whose corners `at` gives.
    pub fn blocked_by(&self, at: &dyn Fn(usize) -> [DVec3; 3], ray: &Ray, reach: f64) -> bool {
        let met = |i| ray_corners(ray, &at(i)).is_some_and(|d| d < reach);
        reach > 0.0 && self.tris.any_before(ray, reach, met)
    }

    /// Nearest triangle hit along the ray: `(distance, triangle index)`, the
    /// same answer as [`Mesh::raycast`].
    pub fn raycast(&self, mesh: &Mesh, ray: &Ray) -> Option<(f64, usize)> {
        self.raycast_by(&|i| mesh.tris[i].p, ray)
    }

    /// [`Self::raycast`] on triangles whose corners `at` gives: those of a
    /// mesh that is kept in less room.
    pub fn raycast_by(&self, at: &dyn Fn(usize) -> [DVec3; 3], ray: &Ray) -> Option<(f64, usize)> {
        let mut best: Option<(f64, usize)> = None;
        self.tris.query(
            ray,
            |_| 0.0,
            |i| {
                if let Some(d) = ray_corners(ray, &at(i)) {
                    // Ties go to the lower index, as in `Mesh::raycast`.
                    if best.is_none_or(|(b, bi)| d < b || (d == b && i < bi)) {
                        best = Some((d, i));
                    }
                }
            },
        );
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic pseudo-random numbers in [0, 1).
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn point(&mut self, size: f64) -> DVec3 {
            DVec3::new(self.next(), self.next(), self.next()) * size
        }
    }

    /// A soup of small random triangles and segments in a 100 mm cube.
    fn soup(n: usize) -> Mesh {
        let mut rng = Lcg(7);
        let mut mesh = Mesh::default();
        for i in 0..n {
            let a = rng.point(100.0);
            let (b, c) = (a + rng.point(4.0), a + rng.point(4.0));
            mesh.push_tri(a, b, c, i as u32);
            mesh.edges.push([a, b]);
            mesh.edge_of.push(i as u32);
        }
        mesh
    }

    fn rays(count: usize) -> Vec<Ray> {
        let mut rng = Lcg(99);
        (0..count)
            .map(|_| {
                let origin = rng.point(100.0) + DVec3::new(0.0, 0.0, 300.0);
                let target = rng.point(100.0);
                Ray {
                    origin,
                    dir: (target - origin).normalize(),
                }
            })
            .collect()
    }

    #[test]
    fn raycast_matches_testing_every_triangle() {
        let mesh = soup(5000);
        let index = PickIndex::new(&mesh, &[]);
        let mut hits = 0;
        for ray in rays(400) {
            let expected = mesh.raycast(&ray);
            assert_eq!(index.raycast(&mesh, &ray), expected);
            // Blocked just behind the nearest hit, not before it.
            match expected {
                Some((d, _)) => {
                    assert!(index.blocked(&mesh, &ray, d + 1e-9));
                    assert!(!index.blocked(&mesh, &ray, d));
                }
                None => assert!(!index.blocked(&mesh, &ray, f64::INFINITY)),
            }
            hits += expected.is_some() as usize;
        }
        assert!(hits > 20, "the test rays hit something ({hits})");
    }

    #[test]
    fn segments_near_a_ray_are_all_found() {
        let mesh = soup(5000);
        let index = PickIndex::new(&mesh, &[]);
        // Distance from a segment to a ray, sampled finely enough for the test.
        let distance = |ray: &Ray, [a, b]: [DVec3; 2]| {
            (0..=50)
                .map(|k| {
                    let p = a.lerp(b, k as f64 / 50.0);
                    let t = (p - ray.origin).dot(ray.dir).max(0.0);
                    (ray.origin + ray.dir * t).distance(p)
                })
                .fold(f64::MAX, f64::min)
        };
        for ray in rays(200) {
            let mut found = Vec::new();
            index.edges.query(&ray, |_| 1.5, |i| found.push(i));
            for (i, seg) in mesh.edges.iter().enumerate() {
                if distance(&ray, *seg) <= 1.5 {
                    assert!(found.contains(&i), "segment {i} within 1.5 mm missed");
                }
            }
        }
    }

    /// A box of single numbers holds the box it stands for, however large or
    /// small its numbers are.
    #[test]
    fn boxes_are_rounded_outwards() {
        for x in [0.0, -0.0, 0.1, -0.1, 1e-60, -1e-60, 123456.789, 1e60, -1e60] {
            let p = DVec3::splat(x);
            assert!(below(p).as_dvec3().cmple(p).all(), "{x}");
            assert!(above(p).as_dvec3().cmpge(p).all(), "{x}");
        }
        assert_eq!(std::mem::size_of::<Node>(), 32);
    }

    #[test]
    fn a_query_tests_few_boxes() {
        let mesh = soup(100_000);
        let index = PickIndex::new(&mesh, &[]);
        let total: usize = rays(100)
            .iter()
            .map(|ray| index.tris.query(ray, |_| 0.0, |_| {}))
            .sum();
        // A full walk would test about 50 000 boxes per ray.
        assert!(total / 100 < 5000, "{} boxes per ray", total / 100);
    }

    #[test]
    fn empty_trees_find_nothing() {
        let index = PickIndex::new(&Mesh::default(), &[]);
        let ray = Ray {
            origin: DVec3::ZERO,
            dir: DVec3::Z,
        };
        assert_eq!(index.raycast(&Mesh::default(), &ray), None);
        assert_eq!(index.vertices.query(&ray, |_| 1.0, |_| panic!()), 0);
    }

    /// The box query returns every item a loop over all of them finds
    /// (closed boxes: touching counts), in increasing order, for boxes of
    /// mixed sizes, flat boxes (a planar face's) and boxes that only share
    /// a face; filtered by the pair test, exactly those.
    #[test]
    fn overlapping_boxes_match_the_full_loop() {
        let mut rng = Lcg(11);
        let mut boxes: Vec<(DVec3, DVec3)> = (0..300)
            .map(|i| {
                let lo = rng.point(100.0);
                let mut size = rng.point(if i % 7 == 0 { 40.0 } else { 6.0 });
                if i % 5 == 0 {
                    size.z = 0.0;
                }
                (lo, lo + size)
            })
            .collect();
        // Two boxes sharing only the face x = 10.
        boxes.push((DVec3::new(0.0, 0.0, 0.0), DVec3::new(10.0, 1.0, 1.0)));
        boxes.push((DVec3::new(10.0, 0.0, 0.0), DVec3::new(20.0, 1.0, 1.0)));
        let tree = Bvh::new(&boxes);
        let meets = |a: &(DVec3, DVec3), b: &(DVec3, DVec3)| a.0.max(b.0).cmple(a.1.min(b.1)).all();
        for q in &boxes {
            let brute: Vec<usize> = (0..boxes.len()).filter(|&i| meets(q, &boxes[i])).collect();
            let found = tree.overlapping(q.0, q.1);
            assert!(found.windows(2).all(|w| w[0] < w[1]));
            let kept: Vec<usize> = found.into_iter().filter(|&i| meets(q, &boxes[i])).collect();
            assert_eq!(kept, brute);
        }
        let n = boxes.len();
        assert!(tree
            .overlapping(boxes[n - 2].0, boxes[n - 2].1)
            .contains(&(n - 1)));
        assert!(Bvh::new(&[])
            .overlapping(DVec3::ZERO, DVec3::ONE)
            .is_empty());
    }
}
