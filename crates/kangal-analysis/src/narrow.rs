// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges and corners of the solid that are held
//! (docs/design/analysis-options.md, "Edges and corners"): which nodes of a
//! mesh they are, and what they stop.
//!
//! The mesh has sets for the faces only. The nodes of an edge are those both
//! of its faces have; where the two faces share several edges, those nearer
//! to this one. A corner is the node all of its faces have nearest to it.

use crate::supports::nodes;
use crate::{AnalysisError, Axes, Hold, Restraint};
use glam::DVec3;
use kangal_fe::FeError;
use kangal_field::Mesh;
use kangal_geom::brep::{EdgeId, FaceId, Solid, VertexId};
use std::collections::BTreeSet;

/// An edge or a corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Narrow {
    Edge(EdgeId),
    Corner(VertexId),
}

/// The parts of an edge its distances and free motions are looked at in.
const PARTS: usize = 64;
/// Points of an edge this part of its length apart are the same.
const SAME: f64 = 1e-3;

/// `edge` as points one after the other.
fn course(solid: &Solid, edge: EdgeId) -> Vec<DVec3> {
    let e = &solid.edges[edge];
    let at = |i: usize| e.eval(e.t0 + (e.t1 - e.t0) * i as f64 / PARTS as f64);
    (0..=PARTS).map(at).collect()
}

fn distance(course: &[DVec3], p: DVec3) -> f64 {
    let to = |w: &[DVec3]| {
        let along = w[1] - w[0];
        let part = (p - w[0]).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        p.distance(w[0] + along * part.clamp(0.0, 1.0))
    };
    course.windows(2).map(to).fold(f64::INFINITY, f64::min)
}

fn length(course: &[DVec3]) -> f64 {
    course.windows(2).map(|w| w[0].distance(w[1])).sum()
}

impl Narrow {
    pub(crate) fn is_of(self, solid: &Solid) -> bool {
        match self {
            Narrow::Edge(e) => e < solid.edges.len(),
            Narrow::Corner(v) => v < solid.vertices.len(),
        }
    }

    /// Places on it that show what it stops.
    pub(crate) fn places(self, solid: &Solid) -> Vec<DVec3> {
        match self {
            Narrow::Edge(e) => course(solid, e).into_iter().step_by(PARTS / 8).collect(),
            Narrow::Corner(v) => vec![solid.vertices[v]],
        }
    }

    fn has(self, solid: &Solid, edge: EdgeId) -> bool {
        match self {
            Narrow::Edge(e) => e == edge,
            Narrow::Corner(v) => {
                let e = &solid.edges[edge];
                e.start == v || e.end == v
            }
        }
    }

    /// The faces that meet in it.
    fn faces(self, solid: &Solid) -> Vec<FaceId> {
        let meets = |f: &FaceId| {
            let mut uses = solid.faces[*f].loops.iter().flatten();
            uses.any(|c| self.has(solid, c.edge))
        };
        (0..solid.faces.len()).filter(meets).collect()
    }

    /// Its nodes in a mesh of `solid`.
    pub(crate) fn nodes(self, solid: &Solid, mesh: &Mesh) -> Result<Vec<u32>, FeError> {
        let faces = self.faces(solid);
        let mut shared: Option<BTreeSet<u32>> = None;
        for &face in &faces {
            let own: BTreeSet<u32> = nodes(mesh, face)?.iter().copied().collect();
            shared = Some(match shared {
                Some(s) => s.intersection(&own).copied().collect(),
                None => own,
            });
        }
        let place = |n: u32| DVec3::from(mesh.nodes[n as usize]);
        let shared = shared.unwrap_or_default().into_iter();
        let found: Vec<u32> = match self {
            Narrow::Edge(edge) => {
                let own = course(solid, edge);
                let near = SAME * length(&own);
                let others: Vec<Vec<DVec3>> = (between(solid, &faces).into_iter())
                    .filter(|e| *e != edge)
                    .map(|e| course(solid, e))
                    .collect();
                let is_own = |n: &u32| {
                    let p = place(*n);
                    let here = distance(&own, p);
                    others.iter().all(|o| here <= distance(o, p) + near)
                };
                shared.filter(is_own).collect()
            }
            Narrow::Corner(v) => {
                let at = solid.vertices[v];
                let off = |n: &u32| place(*n).distance(at);
                let nearest = shared.min_by(|a, b| off(a).total_cmp(&off(b)));
                nearest.into_iter().collect()
            }
        };
        if found.is_empty() {
            // Left out of the mesh as a small detail.
            return Err(FeError::UnknownSet(self.to_string()));
        }
        Ok(found)
    }
}

/// The edges that lie between two of `faces`.
fn between(solid: &Solid, faces: &[FaceId]) -> Vec<EdgeId> {
    let of = |f: &FaceId| -> BTreeSet<EdgeId> {
        let uses = solid.faces[*f].loops.iter().flatten();
        uses.map(|c| c.edge).collect()
    };
    let mut sets = faces.iter().map(of);
    let first = sets.next().unwrap_or_default();
    let all = sets.fold(first, |a, b| a.intersection(&b).copied().collect());
    all.into_iter().collect()
}

impl std::fmt::Display for Narrow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Narrow::Edge(e) => write!(f, "edge:{e}"),
            Narrow::Corner(v) => write!(f, "corner:{v}"),
        }
    }
}

/// The directions `hold` stops in a point, which has no normal of its own.
pub(crate) fn stops(hold: Hold, p: DVec3) -> Vec<DVec3> {
    match hold {
        Hold::Directions { axes, .. } => axes.held_at(p, hold.held()),
        Hold::Clamp | Hold::Carried => Axes::Part.held_at(p, [true; 3]),
        Hold::Slide | Hold::Elastic { .. } | Hold::Resting { .. } => Vec::new(),
    }
}

/// Is what `r` stands on part of `solid`, and can it hold there?
pub(crate) fn check(solid: &Solid, r: &Restraint) -> Result<(), AnalysisError> {
    let whole = r.faces.iter().all(|f| *f < solid.faces.len());
    if !whole || !r.narrow.iter().all(|n| n.is_of(solid)) {
        return Err(AnalysisError::BadInput(
            "a support is not a part of the solid",
        ));
    }
    if r.faces.is_empty() && r.narrow.is_empty() {
        return Err(AnalysisError::BadInput("a support stands on nothing"));
    }
    let needs_face = matches!(
        r.hold,
        Hold::Slide | Hold::Elastic { .. } | Hold::Resting { .. } | Hold::Carried
    );
    if !r.narrow.is_empty() && needs_face {
        return Err(AnalysisError::BadInput(
            "an edge or corner has no face to slide or rest on: clamp it or hold directions",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "narrow_tests.rs"]
mod tests;
