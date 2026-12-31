// SPDX-License-Identifier: AGPL-3.0-or-later
//! The intersections the imprint needs ([`super::imprint`], steps 1 and 2),
//! each computed on its own: on the machine's threads when free-form
//! geometry makes them slow. The imprint takes the results in the order of
//! the plain loops, so what it builds does not depend on the threads.

use super::imprint::{overlap, planes_within_tolerance, Input};
use super::within::one_within_tolerance;
use super::{BooleanError, EdgeRef, FaceRef};
use crate::brep::{EdgeId, FaceId};
use crate::bvh::Bvh;
use crate::curve::Curve;
use crate::intersect::{
    curve_curve_in, curve_surface_in, surface_surface_beside, Aabb, CurveCurveResult,
    CurveSurfaceHit, KnownContact, SurfaceSurface,
};
use crate::parallel::map_if;
use crate::surface::Surface;
use std::collections::HashSet;

/// What an edge of one solid has in common with a face of the other.
pub(super) enum EdgeFace {
    /// The edge lies in the face's surface: how it meets the face's edges.
    Within(Vec<CurveCurveResult>),
    Hits(Vec<CurveSurfaceHit>),
}

/// Edge `edge` of input `x` against face `face` of the other input.
pub(super) struct EdgeCrossing {
    pub x: usize,
    pub edge: EdgeId,
    pub face: FaceId,
    pub found: EdgeFace,
}

/// A face of A against a face of B, in the overlap `region` of their boxes.
pub(super) struct FaceCrossing {
    pub a: FaceId,
    pub b: FaceId,
    pub region: Aabb,
    /// Edges of one of the faces along which it touches the other's surface.
    pub contacts: Vec<EdgeContact>,
    pub found: SurfaceSurface,
}

/// An edge of input `x` along which its face touches the other's surface.
pub(super) struct EdgeContact {
    pub x: usize,
    pub edge: EdgeId,
    pub contact: KnownContact,
}

/// The faces of the other solid whose surfaces hold an edge, by the solid
/// (0: A) and the edge.
pub(super) type Lying = HashSet<(usize, EdgeId, FaceId)>;

/// Whether an intersection with this surface searches it step by step.
fn slow_surface(s: &Surface) -> bool {
    matches!(
        s,
        Surface::Bspline(_) | Surface::Sweep(_) | Surface::Extrusion(_)
    )
}

fn slow_curve(c: &Curve) -> bool {
    matches!(
        c,
        Curve::Intersection(_) | Curve::Spline(_) | Curve::Bspline(_)
    )
}

/// Every edge of one solid against the faces of the other that its box
/// reaches (found in `trees`, the face boxes of each input), the edges of A
/// first, the faces of an edge in increasing order.
pub(super) fn edges_with_faces(
    inputs: &[Input; 2],
    trees: &[Bvh; 2],
) -> Result<Vec<EdgeCrossing>, BooleanError> {
    let mut pairs = Vec::new();
    let mut slow = 0;
    for x in 0..2 {
        let (ix, iy) = (&inputs[x], &inputs[1 - x]);
        for (e, edge) in ix.solid.edges.iter().enumerate() {
            let eb = &ix.edge_boxes[e];
            for f in trees[1 - x].overlapping(eb.min, eb.max) {
                if overlap(eb, &iy.boxes[f]).is_none() {
                    continue;
                }
                let surface = &iy.solid.faces[f].surface;
                slow += usize::from(slow_surface(surface) || slow_curve(&edge.curve));
                pairs.push((x, e, f));
            }
        }
    }
    let found = map_if(slow > 1, pairs.len(), |k| {
        let (x, e, f) = pairs[k];
        if crate::interrupt::stopped() {
            return Err(BooleanError::Stopped);
        }
        edge_with_face(&inputs[x], e, &inputs[1 - x], f)
    });
    (pairs.into_iter().zip(found))
        .map(|((x, edge, face), found)| {
            found.map(|found| EdgeCrossing {
                x,
                edge,
                face,
                found,
            })
        })
        .collect()
}

fn edge_with_face(ix: &Input, e: EdgeId, iy: &Input, f: FaceId) -> Result<EdgeFace, BooleanError> {
    let err = |error| BooleanError::EdgeFace {
        edge: EdgeRef {
            operand: ix.op,
            edge: e,
        },
        face: FaceRef {
            operand: iy.op,
            face: f,
        },
        error,
    };
    let (edge, face) = (&ix.solid.edges[e], &iy.solid.faces[f]);
    let r = curve_surface_in(&edge.curve, edge.t0, edge.t1, &face.surface).map_err(err)?;
    if r.on_surface.is_none() {
        return Ok(EdgeFace::Hits(r.hits));
    }
    let along = face.loops.iter().flatten().map(|ce| {
        // Most edges of a face with many holes are far away.
        if overlap(&ix.edge_boxes[e], &iy.edge_boxes[ce.edge]).is_none() {
            return Ok(CurveCurveResult::default());
        }
        let other = &iy.solid.edges[ce.edge];
        curve_curve_in(
            &edge.curve,
            [edge.t0, edge.t1],
            &other.curve,
            [other.t0, other.t1],
        )
        .map_err(err)
    });
    Ok(EdgeFace::Within(along.collect::<Result<_, _>>()?))
}

/// Every face of A against the faces of B whose boxes reach its own (found
/// in `tree_b`), in increasing order of both. `lying`: the edges found in
/// faces of the other solid.
pub(super) fn faces_with_faces(
    ia: &Input,
    ib: &Input,
    tree_b: &Bvh,
    lying: &Lying,
) -> Result<Vec<FaceCrossing>, BooleanError> {
    let mut pairs = Vec::new();
    let mut slow = 0;
    for (a, face) in ia.solid.faces.iter().enumerate() {
        for b in tree_b.overlapping(ia.boxes[a].min, ia.boxes[a].max) {
            let Some(region) = overlap(&ia.boxes[a], &ib.boxes[b]) else {
                continue;
            };
            slow += usize::from(
                slow_surface(&face.surface) || slow_surface(&ib.solid.faces[b].surface),
            );
            pairs.push((a, b, region));
        }
    }
    let found = map_if(slow > 1, pairs.len(), |k| {
        let (a, b, region) = &pairs[k];
        if crate::interrupt::stopped() {
            return Err(BooleanError::Stopped);
        }
        let (sa, sb) = (&ia.solid.faces[*a].surface, &ib.solid.faces[*b].surface);
        if let Some(kind) = planes_within_tolerance(sa, sb, region) {
            return Ok((Vec::new(), SurfaceSurface::Coincident(kind)));
        }
        if let Some(kind) = one_within_tolerance([ia, ib], [*a, *b], region, lying) {
            return Ok((Vec::new(), SurfaceSurface::Coincident(kind)));
        }
        let contacts = if lying.is_empty() {
            Vec::new()
        } else {
            edge_contacts([ia, ib], [*a, *b], region, lying)
        };
        let known: Vec<KnownContact> = contacts.iter().map(|c| c.contact.clone()).collect();
        let found = surface_surface_beside(sa, sb, region, &known).map_err(|error| {
            BooleanError::FaceFace {
                a: *a,
                b: *b,
                error,
            }
        })?;
        Ok((contacts, found))
    });
    (pairs.into_iter().zip(found))
        .map(|((a, b, region), found)| {
            found.map(|(contacts, found)| FaceCrossing {
                a,
                b,
                region,
                contacts,
                found,
            })
        })
        .collect()
}

/// The edges of `faces` (one of each input) that lie in the other's surface
/// and along which the two touch. Planes that hold a common edge cross or
/// are one: they never touch.
fn edge_contacts(
    inputs: [&Input; 2],
    faces: [FaceId; 2],
    region: &Aabb,
    lying: &Lying,
) -> Vec<EdgeContact> {
    let surfaces = [0, 1].map(|x| &inputs[x].solid.faces[faces[x]].surface);
    if surfaces.iter().all(|s| matches!(s, Surface::Plane(_))) {
        return Vec::new();
    }
    let mut out: Vec<EdgeContact> = Vec::new();
    for x in 0..2 {
        let solid = inputs[x].solid;
        for ce in solid.faces[faces[x]].loops.iter().flatten() {
            let edge = &solid.edges[ce.edge];
            let seen = out.iter().any(|c| (c.x, c.edge) == (x, ce.edge));
            if seen || edge.seam || !lying.contains(&(x, ce.edge, faces[1 - x])) {
                continue;
            }
            let found = KnownContact::along(surfaces, &edge.curve, [edge.t0, edge.t1], region);
            out.extend(found.map(|contact| EdgeContact {
                x,
                edge: ce.edge,
                contact,
            }));
        }
    }
    out
}
