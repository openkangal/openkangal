// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies as the mesh of a room asks them: which side of the skin a point
//! is on, the nearest point of the skin, and how large elements are there.

use super::SpaceBody;
use crate::size::SizeField;
use crate::MeshError;
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId, Solid};
use kangal_geom::solid_distance::{Feature, SolidDistance};

pub(super) struct BodyShape<'a> {
    pub solid: &'a Solid,
    distance: SolidDistance,
    bounds: [DVec3; 2],
    /// The faces at each edge.
    edge_faces: Vec<Vec<FaceId>>,
    /// The size inside.
    pub size: f64,
}

pub(super) fn prepare<'a>(bodies: &[SpaceBody<'a>]) -> Result<Vec<BodyShape<'a>>, MeshError> {
    bodies
        .iter()
        .map(|b| {
            let distance = SolidDistance::new(b.solid)
                .map_err(|e| MeshError::BadInput(format!("{}: {e}", b.name)))?;
            let mut edge_faces = vec![Vec::new(); b.solid.edges.len()];
            for (f, face) in b.solid.faces.iter().enumerate() {
                for ce in face.loops.iter().flatten() {
                    if !edge_faces[ce.edge].contains(&f) {
                        edge_faces[ce.edge].push(f);
                    }
                }
            }
            let (lo, hi) = distance.bounds();
            Ok(BodyShape {
                solid: b.solid,
                distance,
                bounds: [lo, hi],
                edge_faces,
                size: b.options.size,
            })
        })
        .collect()
}

impl BodyShape<'_> {
    /// Is `p` in the box around the body, or nearer to it than `reach`?
    pub fn beside(&self, p: DVec3, reach: f64) -> bool {
        p.distance(p.clamp(self.bounds[0], self.bounds[1])) <= reach
    }

    /// Below 0 inside, above 0 outside, 0 within `touch` of the skin.
    pub fn signed(&self, p: DVec3, touch: f64) -> f64 {
        let near = DVec3::splat(touch);
        if p.cmplt(self.bounds[0] - near).any() || p.cmpgt(self.bounds[1] + near).any() {
            // Of the box: a point outside it is outside the body.
            let q = p.clamp(self.bounds[0], self.bounds[1]);
            return p.distance(q).max(touch * 2.0);
        }
        let d = self.distance.signed_distance(p);
        if d.abs() <= touch {
            0.0
        } else {
            d
        }
    }

    /// The nearest point of the skin and the faces it is on.
    pub fn nearest(&self, p: DVec3) -> (DVec3, Vec<FaceId>) {
        let n = self.distance.nearest(p);
        let faces = match n.feature {
            Feature::Face(f) => vec![f],
            Feature::Edge(e) => self.edge_faces.get(e).cloned().unwrap_or_default(),
        };
        (n.point, faces)
    }

    pub fn faces_of_edge(&self, e: EdgeId) -> &[FaceId] {
        self.edge_faces.get(e).map_or(&[], Vec::as_slice)
    }

    /// The point of edge `e` nearest to `p`.
    pub fn on_edge(&self, e: EdgeId, p: DVec3) -> DVec3 {
        let edge = &self.solid.edges[e];
        edge.eval(edge.curve.project_in(p, edge.t0, edge.t1))
    }
}

/// The wanted length of the edges at a point.
pub(super) struct Sizes<'a> {
    pub field: SizeField,
    pub shapes: &'a [BodyShape<'a>],
}

impl Sizes<'_> {
    pub fn at(&self, p: DVec3) -> f64 {
        let h = self.field.at(p);
        let inside = |b: &&BodyShape| b.size < h && b.signed(p, 0.0) < 0.0;
        self.shapes
            .iter()
            .filter(inside)
            .map(|b| b.size)
            .fold(h, f64::min)
    }
}
