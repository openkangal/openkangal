// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clash between triangle meshes: what an imported mesh (import/mesh.rs)
//! takes part in a clash by, with the tessellation of a solid on the other
//! side. There is no volume to intersect: two meshes clash when their
//! triangles cross or one holds the other, and touch when they come within
//! the contact band (clash.md, "Meshes").
//!
//! The triangles of each side are kept only where the two boxes (grown by
//! the reach) overlap and put in a tree of boxes, so each triangle is tested
//! against its neighbours only.

use glam::DVec3;
use kangal_kernel::bvh::Bvh;
use kangal_kernel::geom::Mesh;
use kangal_kernel::interrupt;
use kangal_kernel::triangle::{segment_hits, triangle_distance, triangles_cross};

/// What two meshes do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meet {
    /// Triangles cross, or one mesh lies inside the other (closed) one.
    pub crossing: bool,
    /// The least distance and its points, when within the reach; 0 where
    /// triangles cross.
    pub nearest: Option<(f64, DVec3, DVec3)>,
}

type Tri = [DVec3; 3];

fn tri_box(t: &Tri) -> (DVec3, DVec3) {
    (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))
}

fn boxes_meet(a: (DVec3, DVec3), b: (DVec3, DVec3), grow: f64) -> bool {
    let g = DVec3::splat(grow);
    (a.0 - g).cmple(b.1).all() && (b.0 - g).cmple(a.1).all()
}

/// The triangles of `m` whose box meets `region`.
fn within(m: &Mesh, region: (DVec3, DVec3)) -> Vec<Tri> {
    m.tris
        .iter()
        .map(|t| t.p)
        .filter(|t| boxes_meet(tri_box(t), region, 0.0))
        .collect()
}

/// Is `p` inside the closed mesh `m` (a ray in a skew direction crosses it
/// an odd number of times)?
pub fn contains(m: &Mesh, p: DVec3) -> bool {
    let Some((lo, hi)) = m.bounds() else {
        return false;
    };
    if !boxes_meet((p, p), (lo, hi), 0.0) {
        return false;
    }
    let far = p + DVec3::new(0.5773, 0.5774, 0.5775).normalize() * (2.0 * (hi - lo).length() + 1.0);
    m.tris.iter().filter(|t| segment_hits(p, far, &t.p)).count() % 2 == 1
}

/// The triangles of each that may come within `reach` of the other.
fn near_each_other(a: &Mesh, b: &Mesh, reach: f64) -> Option<(Vec<Tri>, Vec<Tri>)> {
    let (ba, bb) = (a.bounds()?, b.bounds()?);
    if !boxes_meet(ba, bb, reach) {
        return None;
    }
    let g = DVec3::splat(reach);
    let region = ((ba.0 - g).max(bb.0 - g), (ba.1 + g).min(bb.1 + g));
    Some((within(a, region), within(b, region)))
}

/// Where the triangles of `a` cross those of `b`: the ends of the line two
/// of them have in common, for each two that cross.
pub fn crossings(a: &Mesh, b: &Mesh) -> Vec<[DVec3; 2]> {
    let Some((ta, tb)) = near_each_other(a, b, 0.0) else {
        return Vec::new();
    };
    let boxes: Vec<(DVec3, DVec3)> = tb.iter().map(tri_box).collect();
    let tree = Bvh::new(&boxes);
    let mut out = Vec::new();
    for (i, t) in ta.iter().enumerate() {
        if i % 1024 == 0 && interrupt::stopped() {
            return Vec::new();
        }
        let of_t = tri_box(t);
        for j in tree.overlapping(of_t.0, of_t.1) {
            if boxes_meet(of_t, boxes[j], 0.0) {
                out.extend(common_line(t, &tb[j]));
            }
        }
    }
    out
}

/// The ends of the line two triangles that cross have in common.
fn common_line(a: &Tri, b: &Tri) -> Option<[DVec3; 2]> {
    let through = |of: &Tri, t: &Tri, k: usize| {
        let (p, q) = (of[k], of[(k + 1) % 3]);
        if !segment_hits(p, q, t) {
            return None;
        }
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        let (dp, dq) = (n.dot(p - t[0]), n.dot(q - t[0]));
        Some(p.lerp(q, (dp / (dp - dq)).clamp(0.0, 1.0)))
    };
    let of_a = (0..3).filter_map(|k| through(a, b, k));
    let mut points = of_a.chain((0..3).filter_map(|k| through(b, a, k)));
    let first = points.next()?;
    let far = |p: &DVec3| p.distance_squared(first);
    let last = points.max_by(|x, y| far(x).total_cmp(&far(y)));
    Some([first, last.unwrap_or(first)])
}

/// What meshes `a` and `b` do, the distance looked for up to `reach`.
/// `a_closed` and `b_closed` say which may hold the other.
pub fn meet(a: &Mesh, b: &Mesh, reach: f64, a_closed: bool, b_closed: bool) -> Meet {
    let none = Meet {
        crossing: false,
        nearest: None,
    };
    let Some((ta, tb)) = near_each_other(a, b, reach) else {
        return none;
    };
    let boxes: Vec<(DVec3, DVec3)> = tb.iter().map(tri_box).collect();
    let tree = Bvh::new(&boxes);
    let mut best: Option<(f64, DVec3, DVec3)> = None;
    for (i, t) in ta.iter().enumerate() {
        if i % 1024 == 0 && interrupt::stopped() {
            return none;
        }
        let (lo, hi) = tri_box(t);
        let far = DVec3::splat(best.map_or(reach, |b| b.0));
        for j in tree.overlapping(lo - far, hi + far) {
            // Nearer ones found meanwhile leave less to look at.
            if !boxes_meet((lo, hi), boxes[j], best.map_or(reach, |b| b.0)) {
                continue;
            }
            let (d, p, q) = triangle_distance(t, &tb[j]);
            if d == 0.0 && triangles_cross(t, &tb[j]) {
                return Meet {
                    crossing: true,
                    nearest: Some((0.0, p, q)),
                };
            }
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, p, q));
            }
        }
    }
    // One inside the other.
    if (b_closed && a.tris.first().is_some_and(|t| contains(b, t.p[0])))
        || (a_closed && b.tris.first().is_some_and(|t| contains(a, t.p[0])))
    {
        return Meet {
            crossing: true,
            nearest: None,
        };
    }
    Meet {
        crossing: false,
        nearest: best,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(at: DVec3, size: f64) -> Mesh {
        let data = crate::test_support::cube();
        let mut m = Mesh::default();
        for t in &data.triangles {
            let p = |k: usize| at + data.vertices[t[k] as usize] * size;
            m.push_tri(p(0), p(1), p(2), 0);
        }
        m
    }

    #[test]
    fn crossing_inside_touching_and_apart() {
        let a = cube(DVec3::ZERO, 10.0);
        let crossing = meet(&a, &cube(DVec3::splat(5.0), 10.0), 0.4, true, true);
        assert!(crossing.crossing);
        // They cross along the edges of the cube from 5 to 10 that lie on
        // both: each line on two of its faces.
        let lines = crossings(&a, &cube(DVec3::splat(5.0), 10.0));
        assert!(!lines.is_empty());
        for p in lines.iter().flatten() {
            let on = p.to_array().map(|x| x == 5.0 || x == 10.0);
            assert!(on.iter().filter(|x| **x).count() >= 2, "{p}");
        }
        let inside = meet(&a, &cube(DVec3::splat(2.0), 2.0), 0.4, true, true);
        assert!(inside.crossing);
        let near = meet(&a, &cube(DVec3::new(10.1, 0.0, 0.0), 10.0), 0.4, true, true);
        assert!(!near.crossing);
        assert!((near.nearest.unwrap().0 - 0.1).abs() < 1e-9);
        let far = meet(&a, &cube(DVec3::new(30.0, 0.0, 0.0), 10.0), 0.4, true, true);
        assert_eq!(far.nearest, None);
        // Edge over edge, no corner near: the second lies across the first,
        // turned, its lowest edge 0.3 over the top edges.
        let turned = |p: DVec3| {
            let (s, c) = std::f64::consts::FRAC_PI_4.sin_cos();
            let q = p - DVec3::new(5.0, 5.0, 0.0);
            DVec3::new(q.x, c * q.y - s * q.z, s * q.y + c * q.z)
        };
        let mut above = cube(DVec3::ZERO, 10.0);
        let low = above.tris.iter().flat_map(|t| t.p).map(|p| turned(p).z);
        let low = low.fold(f64::INFINITY, f64::min);
        for t in &mut above.tris {
            // Its length along x reaches past both sides of the first.
            t.p = t
                .p
                .map(|p| turned(p) * DVec3::new(4.0, 1.0, 1.0) + DVec3::new(5.0, 5.0, 10.3 - low));
        }
        let over = meet(&a, &above, 0.4, true, true);
        assert!(!over.crossing);
        assert!((over.nearest.unwrap().0 - 0.3).abs() < 1e-9, "{over:?}");
    }
}
