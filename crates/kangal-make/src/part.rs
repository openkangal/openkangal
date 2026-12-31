// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solid prepared for measuring: spots spread over its faces with their
//! exact normals, how its edges fold, and rays against its triangles.
//!
//! The rays meet the triangles, whose distance from a curved face is that of
//! the picture (a 64th of a turn); what is read from the surfaces themselves
//! (radii, angles, normals) is exact.

use glam::DVec3;
use kangal_kernel::brep::{EdgeId, FaceId, Solid};
use kangal_kernel::bvh::PickIndex;
use kangal_kernel::extents;
use kangal_kernel::geom::{Mesh, Ray};
use std::ops::Range;

/// Spots over the whole part, about; every face gets [`LEAST`] at least.
const SPOTS: f64 = 2500.0;
const LEAST: f64 = 8.0;
/// A triangle is parted into this many times this many at most.
const FINEST: usize = 12;

/// Two faces within this angle go over into each other smoothly.
const SMOOTH: f64 = 0.5 * std::f64::consts::PI / 180.0;

/// A small piece of a face.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub face: FaceId,
    pub p: DVec3,
    /// Out of the material.
    pub n: DVec3,
    pub area: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Smooth,
    /// An outer corner.
    Convex,
    /// An inner corner.
    Concave,
}

/// How two faces meet at the middle of an edge.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub edge: EdgeId,
    pub fold: Fold,
    pub faces: [FaceId; 2],
    pub normals: [DVec3; 2],
    pub at: DVec3,
    /// Along the edge.
    pub along: DVec3,
}

pub struct Part<'a> {
    pub solid: &'a Solid,
    pub mesh: &'a Mesh,
    index: &'a PickIndex,
    pub lo: DVec3,
    pub hi: DVec3,
    pub spots: Vec<Spot>,
    /// Which spots are on a face.
    on: Vec<Range<usize>>,
    /// The triangles of a face.
    triangles: Vec<Vec<u32>>,
    pub joints: Vec<Joint>,
}

impl<'a> Part<'a> {
    /// `None` for a body without faces: an imported mesh, a curve.
    pub fn new(solid: &'a Solid, mesh: &'a Mesh, index: &'a PickIndex) -> Option<Part<'a>> {
        if solid.lumps.is_empty() || solid.faces.is_empty() {
            return None;
        }
        // Not the box of the triangles, which is short of anything round: a
        // blank and a machine's room are reckoned from it.
        let (lo, hi) = extents::extents(solid)?.corners();
        let mut triangles = vec![Vec::new(); solid.faces.len()];
        for (i, t) in mesh.tris.iter().enumerate() {
            triangles.get_mut(t.face as usize)?.push(i as u32);
        }
        let mut part = Part {
            solid,
            mesh,
            index,
            lo,
            hi,
            spots: Vec::new(),
            on: Vec::new(),
            triangles,
            joints: Vec::new(),
        };
        let whole = mesh.area();
        for face in 0..solid.faces.len() {
            let from = part.spots.len();
            part.spread(face, whole);
            part.on.push(from..part.spots.len());
        }
        part.joints = (0..solid.edges.len())
            .filter_map(|e| part.joint(e))
            .collect();
        Some(part)
    }

    /// Puts spots on `face`.
    fn spread(&mut self, face: FaceId, whole: f64) {
        let mesh = self.mesh;
        let size = |i: &u32| {
            let [a, b, c] = mesh.tris[*i as usize].p;
            0.5 * (b - a).cross(c - a).length()
        };
        let own: f64 = self.triangles[face].iter().map(size).sum();
        let step = (whole / SPOTS).min(own / LEAST).max(f64::MIN_POSITIVE);
        let shape = &self.solid.faces[face];
        for i in &self.triangles[face] {
            let area = size(i);
            if area <= 0.0 {
                continue;
            }
            let m = ((area / step).sqrt().ceil() as usize).clamp(1, FINEST);
            let [a, b, c] = mesh.tris[*i as usize].p;
            let (u, v) = ((b - a) / m as f64, (c - a) / m as f64);
            // The middles of m² like triangles, m(m+1)/2 of them upright.
            for j in 0..m {
                for k in 0..m - j {
                    let corner = a + u * j as f64 + v * k as f64;
                    let upright = corner + (u + v) / 3.0;
                    let turned = (j + k + 2 <= m).then(|| corner + (u + v) * (2.0 / 3.0));
                    for p in std::iter::once(upright).chain(turned) {
                        self.spots.push(Spot {
                            face,
                            p,
                            n: shape.normal(shape.surface.project(p)),
                            area: area / (m * m) as f64,
                        });
                    }
                }
            }
        }
    }

    fn joint(&self, edge: EdgeId) -> Option<Joint> {
        let e = &self.solid.edges[edge];
        let faces: [FaceId; 2] = self.solid.edge_faces(edge).try_into().ok()?;
        if e.seam || faces[0] == faces[1] {
            return None;
        }
        let t = 0.5 * (e.t0 + e.t1);
        let at = e.eval(t);
        let normals = faces.map(|f| {
            let face = &self.solid.faces[f];
            face.normal(face.surface.project(at))
        });
        let along = e.curve.d1(t).normalize_or_zero();
        // The material of a face is on the left of its loop.
        let mut uses = self.solid.faces[faces[0]].loops.iter().flatten();
        let against = uses.find(|c| c.edge == edge)?.reversed;
        let into = normals[0].cross(if against { -along } else { along });
        let fold = if normals[0].angle_between(normals[1]) < SMOOTH {
            Fold::Smooth
        } else if into.dot(normals[1]) > 0.0 {
            Fold::Concave
        } else {
            Fold::Convex
        };
        Some(Joint {
            edge,
            fold,
            faces,
            normals,
            at,
            along,
        })
    }

    /// The diagonal of the box around it.
    pub fn size(&self) -> f64 {
        self.lo.distance(self.hi)
    }

    /// A step off a face that rounding does not see.
    pub fn off(&self) -> f64 {
        1e-6 * self.size()
    }

    pub fn on(&self, face: FaceId) -> &[Spot] {
        &self.spots[self.on[face].clone()]
    }

    pub fn area(&self, face: FaceId) -> f64 {
        self.on(face).iter().map(|s| s.area).sum()
    }

    /// The middle of the largest piece of a face: a point to look at.
    pub fn middle(&self, face: FaceId) -> DVec3 {
        let spots = self.on(face);
        let sum: DVec3 = spots.iter().map(|s| s.p * s.area).sum();
        let mean = sum / self.area(face).max(f64::MIN_POSITIVE);
        let near = |a: &&Spot, b: &&Spot| {
            let far = |s: &Spot| s.p.distance_squared(mean);
            far(a).total_cmp(&far(b))
        };
        spots.iter().min_by(near).map_or(mean, |s| s.p)
    }

    /// From where to where a face reaches along `d`.
    pub fn reach(&self, face: FaceId, d: DVec3) -> [f64; 2] {
        extents::faces_along(self.solid, &[face], &[d]).map_or([0.0; 2], |(spans, _)| spans[0])
    }

    /// From where to where the part reaches along each of `dirs`.
    pub fn spans(&self, dirs: &[DVec3]) -> Vec<[f64; 2]> {
        let found = extents::along(self.solid, dirs);
        found.map_or_else(|| vec![[0.0; 2]; dirs.len()], |(spans, _)| spans)
    }

    /// The first face a ray meets, and how far away.
    pub fn hit(&self, origin: DVec3, dir: DVec3) -> Option<(f64, FaceId)> {
        let (far, i) = self.index.raycast(self.mesh, &Ray { origin, dir })?;
        Some((far, self.mesh.tris[i].face as usize))
    }

    /// Is there anything in the way before `far`?
    pub fn blocked(&self, origin: DVec3, dir: DVec3, far: f64) -> bool {
        self.index.blocked(self.mesh, &Ray { origin, dir }, far)
    }

    /// Is the way to the outside free?
    pub fn open(&self, origin: DVec3, dir: DVec3) -> bool {
        !self.blocked(origin, dir, 2.0 * self.size())
    }

    /// The outward normal of `face` at a point on it.
    pub fn normal(&self, face: FaceId, p: DVec3) -> DVec3 {
        let f = &self.solid.faces[face];
        f.normal(f.surface.project(p))
    }

    /// The faces that meet `face` at an edge folded like `fold`.
    pub fn beside(&self, face: FaceId, fold: Fold) -> impl Iterator<Item = FaceId> + '_ {
        let joints = self.joints.iter().filter(move |j| j.fold == fold);
        joints.filter_map(move |j| match j.faces {
            [a, b] if a == face => Some(b),
            [a, b] if b == face => Some(a),
            _ => None,
        })
    }
}
