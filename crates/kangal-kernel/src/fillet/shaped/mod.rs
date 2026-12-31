// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge fillets beyond the plain rolling ball of one radius, and the fillet
//! between two faces (docs/design/fillet-options.md): the shape of the
//! section, the size given as the width between the contacts, edges the
//! fillet keeps, limits where it stops.
//!
//! [`fillet_spec`] sends a request without any of these to
//! [`super::fillet_with`]. Every other one is swept, whatever its edges
//! are: sections along the chain ([`edges`]), surfaces through them
//! (`super::skin`), and surgery on the body's skin ([`cutter`],
//! [`ribbon`]).

mod ball_path;
mod ball_size;
mod corner;
mod cutter;
mod edges;
mod exact;
mod face_ends;
mod face_face;
mod face_lay;
mod limits;
mod mitre;
mod ribbon;
mod rolled;
mod setback;
mod sheets;
mod skin_edges;
mod stretches;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ball_size;
#[cfg(test)]
mod tests_corner;
#[cfg(test)]
mod tests_corner_parts;
#[cfg(test)]
mod tests_face_face;
#[cfg(test)]
mod tests_laws;
#[cfg(test)]
mod tests_limits;
#[cfg(test)]
mod tests_parts;
#[cfg(test)]
mod tests_rolled;
#[cfg(test)]
mod tests_sheets;
#[cfg(test)]
mod tests_skin_edges;
#[cfg(test)]
mod tests_stretches;
mod three_sheets;

pub use ball_size::BallSize;
pub use face_face::{fillet_faces, fillet_faces_sized, FaceFillet};
pub use limits::{FilletLimit, LimitAt};
pub use setback::{CornerSpec, Setback};
pub use sheets::{
    fillet_surfaces, fillet_surfaces_with, RoundEnds, SheetBall, SheetFace, SheetFillet,
    SheetFilletError, SheetRound, SheetSide,
};
pub use three_sheets::fillet_three;

use super::general::{chain_through, Chain, GeneralError, Kind};
use super::odd_first::odd_first;
use super::routes::{is_met, refused};
use super::{
    fillet_variable, fillet_with, variable, FilletError, FilletFace, FilletOptions, Filleted,
    SectionShape, VariableRadius,
};
use crate::brep::{BodyKind, EdgeId, FaceId, Solid, VertexId};
use crate::check::{check_body, check_body_deep_near, Defect};
use crate::dressup::propagate;
use crate::tol;
use cutter::{Cut, Cutter, Patch};
use glam::DVec3;
use ribbon::{OpenEnd, Part};
use setback::{Close, Corner, EndAt};

/// How large a fillet is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FilletSize {
    /// The radius of the ball.
    Radius(f64),
    /// The straight distance between the two contacts of every section: the
    /// ball grows and shrinks along the edge.
    Width(f64),
    /// As far as the edges of [`FilletSpec::keep`]: the ball grows and
    /// shrinks so that it touches the face beside it along them.
    Hold,
}

/// Everything an edge fillet may be asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct FilletSpec {
    pub size: FilletSize,
    pub shape: SectionShape,
    pub options: FilletOptions,
    /// Edges the fillet does not eat: where the ball would reach over one,
    /// it touches the edge instead of the face before it.
    pub keep: Vec<EdgeId>,
    /// Where the fillet stops.
    pub limits: Vec<FilletLimit>,
    /// Edges with a size of their own, of the kind of `size`; it holds along
    /// their whole tangent chain.
    pub own_size: Vec<(EdgeId, f64)>,
    /// The corners where filleted edges meet.
    pub corners: CornerSpec,
    /// A radius that varies along the edges, in place of `size`'s.
    pub law: Option<VariableRadius>,
}

impl FilletSpec {
    /// A circular fillet of `radius` along whole tangent chains.
    pub fn new(radius: f64) -> FilletSpec {
        FilletSpec {
            size: FilletSize::Radius(radius),
            shape: SectionShape::Circular,
            options: FilletOptions::default(),
            keep: Vec::new(),
            limits: Vec::new(),
            own_size: Vec::new(),
            corners: CornerSpec::default(),
            law: None,
        }
    }

    fn validate(&self) -> Result<(), FilletError> {
        let size = match self.size {
            FilletSize::Radius(x) | FilletSize::Width(x) => Some(x),
            FilletSize::Hold => None,
        };
        let law = self.law.iter().flat_map(|l| l.points.iter().map(|p| p.1));
        let mut sizes = self.own_size.iter().map(|o| o.1).chain(size).chain(law);
        if sizes.any(|x| !x.is_finite() || x <= 10.0 * tol::LINEAR || x >= tol::MODEL_SIZE) {
            return Err(FilletError::BadRadius);
        }
        if !self.corners.valid() {
            return Err(FilletError::BadSetback);
        }
        if !self.shape.valid() || self.shape == SectionShape::Flat {
            return Err(FilletError::BadShape);
        }
        Ok(())
    }

    /// The radius, when nothing but [`fillet_with`] is needed.
    fn plain(&self) -> Option<f64> {
        match self.size {
            FilletSize::Radius(r)
                if self.shape == SectionShape::Circular
                    && self.keep.is_empty()
                    && self.own_size.is_empty()
                    && self.corners.is_default()
                    && self.limits.is_empty() =>
            {
                Some(r)
            }
            _ => None,
        }
    }

    /// Is nothing asked for but radii, some edges with their own?
    fn only_radii(&self) -> bool {
        let plain = FilletSpec {
            own_size: Vec::new(),
            ..self.clone()
        };
        plain.plain().is_some() && self.law.is_none() && !self.options.minimal
    }

    /// The radius of edge `e`, where the sizes are radii.
    fn radius_at(&self, solid: &Solid, e: EdgeId) -> f64 {
        let own = self.own_size.iter().rev();
        let mut on = own.filter(|(g, _)| propagate(solid, &[*g]).contains(&e));
        match (on.next(), self.size) {
            (Some(&(_, r)), _) => r,
            (None, FilletSize::Radius(r) | FilletSize::Width(r)) => r,
            (None, FilletSize::Hold) => 0.0,
        }
    }

    /// The size along `chain`.
    fn size_of(&self, chain: &Chain) -> FilletSize {
        let own = self.own_size.iter().rev();
        let own = own.clone().find(|(e, _)| chain.edges.contains(e));
        match (self.size, own) {
            (size, None) => size,
            (FilletSize::Radius(_), Some(&(_, x))) => FilletSize::Radius(x),
            (FilletSize::Width(_), Some(&(_, x))) => FilletSize::Width(x),
            (FilletSize::Hold, _) => FilletSize::Hold,
        }
    }
}

/// Fillets `edges` of `solid` as `spec` says (see the module docs). A sheet is
/// taken too: its edges are rounded on the side they are hollow to
/// ([`skin_edges`]).
pub fn fillet_spec(
    solid: &Solid,
    edges: &[EdgeId],
    spec: &FilletSpec,
) -> Result<Filleted, FilletError> {
    spec.validate()?;
    let ball = |_: &Chain| None;
    if solid.kind() == Some(BodyKind::Sheet) {
        let made = skin_edges::fillet_skin(solid, edges, spec);
        return crate::diag::refused(module_path!(), "fillet of a sheet", made);
    }
    if let Some(radius) = spec.plain() {
        let made = match &spec.law {
            None => fillet_with(solid, edges, radius, &spec.options),
            Some(law) => fillet_variable(solid, edges, law, &spec.options),
        };
        return match made {
            // Edges the ball cannot turn between are closed with a patch.
            Err(e @ FilletError::UnsupportedVertex { .. }) => {
                swept(solid, edges, spec, &ball).map_err(|_| e)
            }
            made => made,
        };
    }
    // Radii of their own (3 at the feet, 5 above): a corner of both kinds is
    // still exact when it can be made in two steps.
    if spec.only_radii() {
        let size = |e: EdgeId| spec.radius_at(solid, e);
        if let Some(made) = odd_first(solid, edges, &size) {
            return Ok(made);
        }
    }
    crate::diag::refused(module_path!(), "fillet", swept(solid, edges, spec, &ball))
}

/// Chamfers `edges` of `solid` with the section `kind` gives for each chain
/// (a [`Kind::Chamfer`]), stopped at `limits` and, with `minimal`, where the
/// edges go on tangent without being asked for. The chamfer's faces are
/// told as a fillet's.
pub(crate) fn chamfer(
    solid: &Solid,
    edges: &[EdgeId],
    kind: &dyn Fn(&Chain) -> Kind,
    limits: &[FilletLimit],
    minimal: bool,
) -> Result<Filleted, FilletError> {
    let spec = FilletSpec {
        shape: SectionShape::Flat,
        limits: limits.to_vec(),
        options: FilletOptions {
            minimal,
            ..FilletOptions::default()
        },
        ..FilletSpec::new(1.0)
    };
    swept(solid, edges, &spec, &|c| Some(kind(c)))
}

fn swept(
    solid: &Solid,
    edges: &[EdgeId],
    spec: &FilletSpec,
    chamfer: &dyn Fn(&Chain) -> Option<Kind>,
) -> Result<Filleted, FilletError> {
    if edges.is_empty() {
        return Err(FilletError::NoEdges);
    }
    check_body(solid).map_err(FilletError::InvalidInput)?;
    let mut all = edges.iter().chain(&spec.keep);
    if let Some(&e) = all.find(|&&e| e >= solid.edges.len()) {
        return Err(FilletError::UnknownEdge(e));
    }
    let mut list: Vec<EdgeId> = Vec::new();
    for &e in edges {
        if !list.contains(&e) {
            list.push(e);
        }
    }
    if !spec.options.minimal {
        list = propagate(solid, &list);
    }
    let unsupported = |e: EdgeId, what| FilletError::Unsupported {
        edge: e,
        faces: solid.edge_faces(e),
        what,
    };
    if let Some(&e) = list.iter().find(|e| spec.keep.contains(e)) {
        return Err(unsupported(e, "an edge cannot be filleted and kept"));
    }
    let mut chains: Vec<Chain> = Vec::new();
    for &e in &list {
        if chains.iter().any(|c| c.edges.contains(&e)) {
            continue;
        }
        chains.push(chain_through(solid, e, true).map_err(|what| unsupported(e, what))?);
    }
    if !spec.options.minimal {
        for &e in chains.iter().flat_map(|c| &c.edges) {
            if !list.contains(&e) {
                list.push(e);
            }
        }
    }
    let beside = |e: EdgeId| {
        let faces = solid.edge_faces(e);
        chains
            .iter()
            .any(|c| faces.iter().any(|f| c.faces().contains(f)))
    };
    if let Some(&e) = spec.keep.iter().find(|&&e| !beside(e)) {
        return Err(unsupported(
            e,
            "the edge to keep does not bound a face beside the filleted edges",
        ));
    }
    let mut on_chains = limits::on_chains(solid, &chains, &list, spec)?;
    if let Some(law) = &spec.law {
        let on = |c: &Chain| variable::points_on(solid, c, law);
        let placed: Vec<(DVec3, f64)> = chains.iter().flat_map(on).collect();
        if law.points.iter().any(|p| !placed.contains(p)) {
            return Err(variable::off_the_edges(solid, list[0]));
        }
    }
    if on_chains.iter().all(|s| s.is_empty()) {
        return Err(unsupported(
            list[0],
            "the limiting elements leave nothing of the fillet (reverse one, or move it)",
        ));
    }
    let refuse = |chain: &Chain, e| refused(e, chain.edges[0], chain.faces(), &[]);
    let mut tracks: Vec<Option<edges::Track>> = Vec::new();
    for (chain, spans) in chains.iter().zip(&on_chains) {
        if spans.is_empty() {
            tracks.push(None);
            continue;
        }
        if spec.shape == SectionShape::Flat && is_met(solid, chain, &list) {
            return Err(unsupported(chain.edges[0], CHAMFERS_MEET));
        }
        let own = FilletSpec {
            size: spec.size_of(chain),
            ..spec.clone()
        };
        let track = edges::Track::new(solid, chain, &own, chamfer(chain));
        tracks.push(Some(track.map_err(|e| refuse(chain, e))?));
    }
    let corners = setback::plan(solid, &chains, &tracks, &mut on_chains, spec)?;
    let mut cutter = Cutter::new(solid);
    let mut patches: Vec<Patch> = Vec::new();
    let mut made: Vec<FilletFace> = Vec::new();
    let mut may_go: Vec<FaceId> = Vec::new();
    let mut open: Vec<(EndAt, OpenEnd)> = Vec::new();
    for (c, (chain, spans)) in chains.iter().zip(&on_chains).enumerate() {
        let Some(track) = &tracks[c] else { continue };
        may_go.extend(track.may_go());
        for (k, span) in spans.iter().enumerate() {
            track.runs_on(span).map_err(|e| refuse(chain, e))?;
            let laid = track.lay(&mut cutter, span).map_err(|e| refuse(chain, e))?;
            for (i, end) in laid.open.into_iter().enumerate() {
                let at = EndAt {
                    chain: c,
                    span: k,
                    last: i == 1,
                };
                open.extend(end.map(|e| (at, e)));
            }
            for (patch, part) in laid.patches {
                patches.push(patch);
                made.push(match part {
                    Part::Ribbon(along) => FilletFace::Fillet {
                        edge: along[0],
                        merged: along[1..].to_vec(),
                    },
                    Part::End(k) => span.end_face(k).ok_or(FilletError::DoesNotFit {
                        faces: chain.faces(),
                    })?,
                });
            }
        }
    }
    let closing = close_corners(solid, &mut cutter, corners, open, &mut patches, spec)?;
    for (vertex, patch) in closing {
        patches.push(patch);
        made.push(FilletFace::Corner { vertex });
    }
    let beside: Vec<FaceId> = chains.iter().flat_map(Chain::faces).collect();
    let cut = cutter
        .finish(patches, &|f| may_go.contains(&f))
        .map_err(|e| refused(e, list[0], solid.edge_faces(list[0]), &[]))?;
    let (solid, faces) = checked(cut, made, &beside)?;
    Ok(Filleted {
        solid,
        faces,
        edges: list,
    })
}

/// Closes `corners`: the patches between the ends `open` of the fillets laid in
/// `patches`, each with its corner's vertex.
fn close_corners(
    solid: &Solid,
    cutter: &mut Cutter,
    corners: Vec<Corner>,
    mut open: Vec<(EndAt, OpenEnd)>,
    patches: &mut [Patch],
    spec: &FilletSpec,
) -> Result<Vec<(VertexId, Patch)>, FilletError> {
    let refuse = |vertex: VertexId, e: GeneralError| match e {
        GeneralError::Unsupported(what) => FilletError::UnsupportedVertex {
            vertex,
            faces: solid.vertex_faces(vertex),
            what,
        },
        e => refused(e, 0, solid.vertex_faces(vertex), &[]),
    };
    let mut holes = Vec::new();
    let mut rolled_in = Vec::new();
    for corner in corners {
        let ends: Vec<(OpenEnd, bool)> = corner
            .ends
            .iter()
            .filter_map(|at| {
                let k = open.iter().position(|(o, _)| o == at)?;
                Some((open.swap_remove(k).1, at.last))
            })
            .collect();
        if corner.close == Close::Mitre {
            let [(a, _), (b, _)] = &ends[..] else {
                continue;
            };
            mitre::join(cutter, [a, b], patches).map_err(|e| refuse(corner.vertex, e))?;
            continue;
        }
        if let Close::Rolled(rolled) = corner.close {
            let patch = rolled.close(cutter, &ends, patches);
            rolled_in.push((corner.vertex, patch.map_err(|e| refuse(corner.vertex, e))?));
            continue;
        }
        let hole = corner::Hole::new(cutter, &ends, spec.corners.curvature);
        holes.push((corner.vertex, hole.map_err(|e| refuse(corner.vertex, e))?));
    }
    // Finding a fill takes longer than everything else.
    let fills = crate::parallel::map(holes.len(), |i| holes[i].1.fill());
    let mut out = rolled_in;
    for ((vertex, hole), fill) in holes.into_iter().zip(fills) {
        let closed = fill.and_then(|f| hole.close(cutter, f, patches));
        let closed = closed.map_err(|e| refuse(vertex, e))?;
        out.extend(closed.into_iter().map(|p| (vertex, p)));
    }
    Ok(out)
}

/// Why chamfered edges that meet are refused.
const CHAMFERS_MEET: &str = "other chamfered edges meet this one at its end: a chamfer that stops at a limit has no corner yet (chamfer the edges that meet in a feature of their own, without limits)";

/// The solid of `cut` once it is known to be sound, with what its faces are:
/// `made` for the new ones. The faces `beside` the fillet name a refusal.
fn checked(
    cut: Cut,
    made: Vec<FilletFace>,
    beside: &[FaceId],
) -> Result<(Solid, Vec<FilletFace>), FilletError> {
    let Cut { solid, from } = cut;
    // The new faces may run into something the edges say nothing of (a hole
    // under the edge): the deep check looks at them against every other.
    let new: Vec<bool> = from.iter().map(Option::is_none).collect();
    check_body_deep_near(&solid, &new).map_err(|defects| {
        let hit = defects.iter().flat_map(|d| match d {
            Defect::FacesCross { a, b } => vec![*a, *b],
            _ => Vec::new(),
        });
        let mut faces: Vec<FaceId> = hit
            .filter_map(|f| from[f])
            .chain(beside.iter().copied())
            .collect();
        faces.sort_unstable();
        faces.dedup();
        FilletError::DoesNotFit { faces }
    })?;
    let mut made = made.into_iter();
    let faces = from
        .iter()
        .map(|f| match f {
            Some(face) => Some(FilletFace::Input {
                face: *face,
                modified: beside.contains(face),
            }),
            None => made.next(),
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(FilletError::DoesNotFit {
            faces: beside.to_vec(),
        })?;
    Ok((solid, faces))
}
