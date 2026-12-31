// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the finders ask of a solid many times, worked out once: which faces
//! meet at an edge and in which of their loops, points and areas of the faces,
//! and how two faces meet.

use super::measure;
use crate::brep::{CoEdge, EdgeId, FaceId, Solid};
use crate::curve::Curve;
use crate::geom::Mesh;
use crate::shading::smooth_edges;
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// So many pieces an edge is measured in.
const PIECES: usize = 32;

/// A use of an edge: the face and which of its loops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Use {
    pub face: FaceId,
    pub ring: usize,
}

pub(super) struct Look<'a> {
    pub solid: &'a Solid,
    /// The corners of the triangles of each face.
    pub points: Vec<Vec<DVec3>>,
    pub area: Vec<f64>,
    /// The lengths of all loops of each face together.
    pub rim: Vec<f64>,
    uses: Vec<Vec<Use>>,
    /// Edges over which two faces run on smoothly.
    pub smooth: Vec<bool>,
    pub length: Vec<f64>,
}

impl<'a> Look<'a> {
    pub fn new(solid: &'a Solid, mesh: &Mesh) -> Look<'a> {
        let n = solid.faces.len();
        let (mut points, mut area) = (vec![Vec::new(); n], vec![0.0; n]);
        for t in &mesh.tris {
            let f = t.face as usize;
            if f < n {
                points[f].extend(t.p);
                area[f] += 0.5 * (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
            }
        }
        let length: Vec<f64> = (0..solid.edges.len()).map(|e| length(solid, e)).collect();
        let mut uses = vec![Vec::new(); solid.edges.len()];
        let mut rim = vec![0.0; n];
        for (face, f) in solid.faces.iter().enumerate() {
            for (ring, l) in f.loops.iter().enumerate() {
                for c in l {
                    uses[c.edge].push(Use { face, ring });
                    if !solid.edges[c.edge].seam {
                        rim[face] += length[c.edge];
                    }
                }
            }
        }
        Look {
            solid,
            points,
            area,
            rim,
            uses,
            smooth: smooth_edges(solid),
            length,
        }
    }

    /// The other face at edge `e` of `face`, with its loop there.
    pub fn across(&self, face: FaceId, e: EdgeId) -> Option<Use> {
        self.uses[e].iter().copied().find(|u| u.face != face)
    }

    /// Twice the area over the rim: the width of a narrow face.
    pub fn width(&self, face: FaceId) -> f64 {
        match self.rim[face] > 0.0 {
            true => 2.0 * self.area[face] / self.rim[face],
            false => f64::INFINITY,
        }
    }

    /// The points of `faces` together.
    pub fn cloud(&self, faces: &[FaceId]) -> Vec<DVec3> {
        faces
            .iter()
            .flat_map(|f| self.points[*f].iter().copied())
            .collect()
    }

    /// Where the round edges of `faces` reach farthest along `d` and against it:
    /// between the corners of the triangles.
    pub fn farthest(&self, faces: &[FaceId], d: DVec3) -> Vec<DVec3> {
        let edges = (faces.iter()).flat_map(|f| self.solid.faces[*f].loops.iter().flatten());
        let mut out = Vec::new();
        for e in edges.map(|c| &self.solid.edges[c.edge]) {
            let (x, y) = match &e.curve {
                Curve::Circle(c) => (c.x.dot(d), c.y.dot(d)),
                Curve::Ellipse(c) => (c.a * c.x.dot(d), c.b * c.y.dot(d)),
                _ => continue,
            };
            // `x cos t + y sin t` is largest at the angle of (x, y).
            let most = y.atan2(x);
            for t in [most, most + PI] {
                let t = e.t0 + (t - e.t0).rem_euclid(TAU);
                if t <= e.t1 {
                    out.push(e.eval(t));
                }
            }
        }
        out
    }

    /// The way out of the material at `p`, a point of `face`.
    pub fn outward(&self, face: FaceId, p: DVec3) -> DVec3 {
        let f = &self.solid.faces[face];
        f.normal(f.surface.project(p))
    }

    /// How `face` meets `other` in the middle of `c`, one of its co-edges: the
    /// angle its normal turns by, above zero over an outer corner and below
    /// over an inner one.
    pub fn fold(&self, face: FaceId, c: CoEdge, other: FaceId) -> f64 {
        let e = &self.solid.edges[c.edge];
        let mid = 0.5 * (e.t0 + e.t1);
        let step = 1e-4 * (e.t1 - e.t0);
        let p = e.eval(mid);
        let along = (e.eval(mid + step) - e.eval(mid - step)).normalize_or_zero();
        let along = if c.reversed { -along } else { along };
        let (own, next) = (self.outward(face, p), self.outward(other, p));
        // The material of a face is on the left of its co-edges.
        let inwards = own.cross(along);
        let angle = own.dot(next).clamp(-1.0, 1.0).acos();
        match inwards.dot(next) < 0.0 {
            true => angle,
            false => -angle,
        }
    }

    /// Can `face` belong to a detail not larger than `below`? No for a face
    /// that is wider in two directions; how it is turned does not count.
    pub fn may_be_small(&self, face: FaceId, below: f64) -> bool {
        use crate::surface::Surface;
        if let Surface::Cylinder(c) = &self.solid.faces[face].surface {
            if 2.0 * c.radius <= below {
                return true;
            }
        }
        let points = &self.points[face];
        let Some(first) = points.first() else {
            return true;
        };
        let from = farthest(points, *first);
        let to = farthest(points, from);
        let Some(along) = (to - from).try_normalize() else {
            return true;
        };
        let (x, y) = along.any_orthonormal_pair();
        let across = measure::outline(measure::flat(points, x, y));
        let wide = across
            .iter()
            .flat_map(|a| across.iter().map(move |b| a.distance(*b)));
        // Across the diagonal a narrow rectangle looks up to twice as wide.
        wide.fold(0.0, f64::max) <= 2.0 * below
    }
}

fn farthest(points: &[DVec3], from: DVec3) -> DVec3 {
    let far = points
        .iter()
        .max_by(|a, b| a.distance(from).total_cmp(&b.distance(from)));
    far.copied().unwrap_or(from)
}

/// The length of edge `e`, mm.
pub(super) fn length(solid: &Solid, e: EdgeId) -> f64 {
    let e = &solid.edges[e];
    let at = |k: usize| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / PIECES as f64);
    (0..PIECES).map(|k| at(k).distance(at(k + 1))).sum()
}
