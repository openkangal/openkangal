// SPDX-License-Identifier: AGPL-3.0-or-later
//! Basic geometry: planes, rays and the display/picking mesh.

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// An oriented plane with a 2D frame (`x`, `y` are unit and orthogonal).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub origin: DVec3,
    pub x: DVec3,
    pub y: DVec3,
}

impl Plane {
    pub const XY: Plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    pub const YZ: Plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    pub const ZX: Plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Z,
        y: DVec3::X,
    };

    pub fn normal(&self) -> DVec3 {
        self.x.cross(self.y)
    }

    /// World position of the plane point `p` lifted by `h` along the normal.
    pub fn point(&self, p: DVec2, h: f64) -> DVec3 {
        self.origin + self.x * p.x + self.y * p.y + self.normal() * h
    }

    pub fn project(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.x), d.dot(self.y))
    }

    pub fn intersect(&self, ray: &Ray) -> Option<DVec3> {
        let n = self.normal();
        let denom = ray.dir.dot(n);
        if denom.abs() < 1e-12 {
            return None;
        }
        let t = (self.origin - ray.origin).dot(n) / denom;
        Some(ray.origin + ray.dir * t)
    }
}

/// A right-handed orthonormal frame: the placement of a surface or a primitive.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub origin: DVec3,
    pub x: DVec3,
    pub y: DVec3,
    /// `x × y`, stored for speed.
    pub z: DVec3,
}

impl Frame {
    pub const WORLD: Frame = Frame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    };

    /// The frame at `origin` with axis `z` and its `x` axis as close to `x_hint`
    /// as possible. `None` when `z` is zero or `x_hint` is parallel to it.
    pub fn new(origin: DVec3, z: DVec3, x_hint: DVec3) -> Option<Frame> {
        let z = z.try_normalize()?;
        let x = x_hint.reject_from_normalized(z).try_normalize()?;
        let frame = Frame {
            origin,
            x,
            y: z.cross(x),
            z,
        };
        frame.is_valid().then_some(frame)
    }

    /// The frame of a plane: same origin and axes, `z` along the plane normal.
    pub fn from_plane(plane: &Plane) -> Frame {
        Frame {
            origin: plane.origin,
            x: plane.x,
            y: plane.y,
            z: plane.normal(),
        }
    }

    /// Finite, orthonormal and right-handed within [`crate::tol::PARAM`].
    pub fn is_valid(&self) -> bool {
        let unit = |v: DVec3| v.is_finite() && (v.length() - 1.0).abs() <= crate::tol::PARAM;
        self.origin.is_finite()
            && unit(self.x)
            && unit(self.y)
            && unit(self.z)
            && self.x.dot(self.y).abs() <= crate::tol::PARAM
            && (self.x.cross(self.y) - self.z).length() <= crate::tol::PARAM
    }

    /// Coordinates of the world point `p` in this frame.
    pub fn to_local(&self, p: DVec3) -> DVec3 {
        let d = p - self.origin;
        DVec3::new(d.dot(self.x), d.dot(self.y), d.dot(self.z))
    }

    /// World position of the local point `l`.
    pub fn to_world(&self, l: DVec3) -> DVec3 {
        self.origin + self.x * l.x + self.y * l.y + self.z * l.z
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: DVec3,
    pub dir: DVec3,
}

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub p: [DVec3; 3],
    pub normal: DVec3,
    /// Index of the face this triangle belongs to (stable within one feature).
    pub face: u32,
}

/// A solid a mesh was made of, and where it stands in the mesh. Many places
/// share the one solid, and what is made of it for drawing.
#[derive(Clone, Debug)]
pub struct Exact {
    pub solid: Arc<crate::brep::Solid>,
    /// A motion, no mirror.
    pub at: crate::transform::Transform,
}

/// Tessellated shape used for display and picking.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub tris: Vec<Tri>,
    /// Sharp edges, drawn as lines.
    pub edges: Vec<[DVec3; 2]>,
    /// For every segment in `edges`, the B-rep edge it belongs to.
    pub edge_of: Vec<u32>,
    /// The solids it is a mesh of, where it is to be drawn finer than it
    /// is ([`crate::tess::preview_mesh`]); empty: its triangles are all there is.
    pub exact: Vec<Exact>,
}

impl Mesh {
    /// The mesh moved by `t` (a motion, no mirror), its exact solids with it.
    pub fn moved(&self, t: &crate::transform::Transform) -> Mesh {
        let tris = self.tris.iter().map(|tri| Tri {
            p: tri.p.map(|p| t.point(p)),
            normal: t.direction(tri.normal),
            face: tri.face,
        });
        Mesh {
            tris: tris.collect(),
            edges: (self.edges.iter()).map(|e| e.map(|p| t.point(p))).collect(),
            edge_of: self.edge_of.clone(),
            exact: (self.exact.iter())
                .map(|e| Exact {
                    solid: e.solid.clone(),
                    at: e.at.then(t),
                })
                .collect(),
        }
    }

    /// Takes in what `other` draws, beside what is there.
    pub fn join(&mut self, other: Mesh) {
        if other.tris.is_empty() && other.edges.is_empty() {
            return;
        }
        // One part without its exact solid, and the whole has none.
        let whole = self.tris.is_empty() && self.edges.is_empty() || !self.exact.is_empty();
        if whole && !other.exact.is_empty() {
            self.exact.extend(other.exact);
        } else {
            self.exact.clear();
        }
        self.tris.extend(other.tris);
        self.edges.extend(other.edges);
        self.edge_of.extend(other.edge_of);
    }

    /// Adds a triangle. One with a non-finite corner (a NaN from a degenerate
    /// evaluation) is left out: it would poison the volume, the bounds and the
    /// pick index of the whole mesh.
    pub fn push_tri(&mut self, a: DVec3, b: DVec3, c: DVec3, face: u32) {
        if !(a.is_finite() && b.is_finite() && c.is_finite()) {
            return;
        }
        let normal = (b - a).cross(c - a).normalize_or_zero();
        self.tris.push(Tri {
            p: [a, b, c],
            normal,
            face,
        });
    }

    /// Signed volume; positive when all triangles face outwards.
    pub fn volume(&self) -> f64 {
        self.tris
            .iter()
            .map(|t| t.p[0].dot(t.p[1].cross(t.p[2])) / 6.0)
            .sum()
    }

    /// Total triangle area.
    pub fn area(&self) -> f64 {
        self.tris
            .iter()
            .map(|t| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length() / 2.0)
            .sum()
    }

    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut it = self.tris.iter().flat_map(|t| t.p);
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    /// Nearest hit along the ray: `(distance, triangle index)`. Tests every
    /// triangle; [`crate::bvh::PickIndex`] does the same in logarithmic time.
    pub fn raycast(&self, ray: &Ray) -> Option<(f64, usize)> {
        let mut best: Option<(f64, usize)> = None;
        for (i, t) in self.tris.iter().enumerate() {
            if let Some(dist) = ray_triangle(ray, t) {
                if best.is_none_or(|(d, _)| dist < d) {
                    best = Some((dist, i));
                }
            }
        }
        best
    }
}

/// Distance along the ray to the triangle, if the ray hits it (Möller–Trumbore).
pub fn ray_triangle(ray: &Ray, t: &Tri) -> Option<f64> {
    ray_corners(ray, &t.p)
}

/// So near an edge, in parts of the triangle, the side a ray passes on is told
/// by [`passes_through`]: far more than rounding makes of it.
const AT_EDGE: f64 = 1e-6;

/// Whether the line of `ray` passes on the same side of all three edges.
///
/// Decision: each edge is judged from its two ends alone, so that the two
/// triangles at it get exactly opposite numbers. Judged by their own corners
/// both could say "beside me" by a rounding, and the ray went through a closed
/// skin and met the wall behind it.
fn passes_through(ray: &Ray, p: &[DVec3; 3]) -> bool {
    let [a, b, c] = p.map(|p| p - ray.origin);
    let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| p.cross(q).dot(ray.dir));
    sides.iter().all(|&s| s >= 0.0) || sides.iter().all(|&s| s <= 0.0)
}

/// [`ray_triangle`] for the corners alone.
pub fn ray_corners(ray: &Ray, p: &[DVec3; 3]) -> Option<f64> {
    let e1 = p[1] - p[0];
    let e2 = p[2] - p[0];
    let h = ray.dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = ray.origin - p[0];
    let u = s.dot(h) / det;
    let q = s.cross(e1);
    let v = ray.dir.dot(q) / det;
    let inside = u.min(v).min(1.0 - u - v);
    if inside < -AT_EDGE || inside < AT_EDGE && !passes_through(ray, p) {
        return None;
    }
    let dist = e2.dot(q) / det;
    (dist >= 0.0).then_some(dist)
}

#[cfg(test)]
mod mesh_tests {
    use super::*;

    /// Rays at the edge two triangles of one plane share meet one of them, from
    /// every side.
    #[test]
    fn no_ray_slips_between_two_triangles() {
        let (a, b) = (DVec3::new(-4.9, 1.1, 0.3), DVec3::new(4.7, -1.3, 7.1));
        let c = DVec3::new(0.7, 6.3, 2.9);
        let d = a + b - c;
        let both = [[a, b, c], [b, a, d]];
        for k in 1..200 {
            let at = a.lerp(b, f64::from(k) / 200.0);
            for m in 0..60 {
                let turn = f64::from(m) * 0.37;
                let origin = DVec3::new(200.0 * turn.cos(), 200.0 * turn.sin(), 90.0);
                let dir = (at - origin).normalize();
                let ray = Ray { origin, dir };
                let met = both.iter().find_map(|p| ray_corners(&ray, p));
                let far = met.unwrap_or_else(|| panic!("ray {m} slips through at {at}"));
                assert!((far - at.distance(origin)).abs() < 1e-9);
                // Clearly beside them it meets neither.
                let dir = (at + (c - d) * 3.0 - origin).normalize();
                let beside = Ray { origin, dir };
                assert!(both.iter().all(|p| ray_corners(&beside, p).is_none()));
            }
        }
    }

    /// A triangle with a NaN corner is not added; the volume, area and bounds
    /// of the mesh stay finite.
    #[test]
    fn a_nan_triangle_does_not_poison_the_mesh() {
        let mut m = Mesh::default();
        let (o, x, y, z) = (DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z);
        // A unit tetrahedron, outward.
        m.push_tri(o, y, x, 0);
        m.push_tri(o, x, z, 0);
        m.push_tri(o, z, y, 0);
        m.push_tri(x, y, z, 0);
        m.push_tri(x, DVec3::new(f64::NAN, 0.0, 0.0), z, 0);
        m.push_tri(x, y, DVec3::splat(f64::INFINITY), 0);
        assert_eq!(m.tris.len(), 4);
        assert!((m.volume() - 1.0 / 6.0).abs() < 1e-15);
        assert!(m.area().is_finite());
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!((lo, hi), (DVec3::ZERO, DVec3::ONE));
    }
}
