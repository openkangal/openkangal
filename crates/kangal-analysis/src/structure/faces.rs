// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces of the joints on the meshes: groups of faces as one set, the
//! pieces without a sharp edge, exact normals and the gaps the shapes leave
//! (docs/design/analysis-bodies.md).

use super::loose::by_body;
use super::{Body, BodyFace};
use crate::compute::solve_error;
use crate::supports::{nodes, normals, sides};
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::coupling::{FaceRef, NodeNormals};
use kangal_field::Mesh;
use kangal_geom::brep::{FaceId, Solid};
use std::collections::BTreeMap;

/// Two faces whose normals at a common node are closer than this (cosine)
/// go on smoothly.
const SMOOTH: f64 = 0.9;
/// Gaps below this are those of the kernel's rounding, mm.
const TOUCHES: f64 = 1e-6;

/// Faces of one body as one set of its mesh.
#[derive(Clone, Debug)]
pub(super) struct Group {
    pub body: usize,
    pub faces: Vec<FaceId>,
    pub at: FaceRef,
    /// The exact normals of the surfaces at the nodes.
    pub normals: NodeNormals,
}

/// Puts `faces` of body `body` into its mesh as the set `name`.
pub(super) fn group(
    bodies: &[Body],
    meshes: &mut [Mesh],
    body: usize,
    faces: Vec<FaceId>,
    name: String,
) -> Result<Group, AnalysisError> {
    let mesh = &mut meshes[body];
    let mut all = Vec::new();
    let mut sums: BTreeMap<u32, DVec3> = BTreeMap::new();
    for &face in &faces {
        all.extend_from_slice(sides(mesh, face).map_err(solve_error)?);
        for (n, normal) in normals(bodies[body].solid, face, mesh).map_err(solve_error)? {
            *sums.entry(n).or_default() += normal;
        }
    }
    mesh.side_sets.insert(name.clone(), all);
    // Where faces of a sharp group cancel, the elements know better.
    let unit = |(n, sum): (u32, DVec3)| Some((n, sum.try_normalize()?.to_array()));
    Ok(Group {
        body,
        faces,
        at: FaceRef::new(body, name),
        normals: sums.into_iter().filter_map(unit).collect(),
    })
}

/// The pieces of `faces` that go on smoothly, body by body.
pub(super) fn smooth_pieces(
    bodies: &[Body],
    meshes: &[Mesh],
    faces: &[BodyFace],
) -> Result<Vec<(usize, Vec<FaceId>)>, AnalysisError> {
    let mut out = Vec::new();
    for (body, faces) in by_body(faces) {
        // The pieces a new face touches become one with it.
        let mut pieces: Vec<(Vec<FaceId>, BTreeMap<u32, DVec3>)> = Vec::new();
        for face in faces {
            let of = normals(bodies[body].solid, face, &meshes[body]).map_err(solve_error)?;
            let goes_on = |piece: &BTreeMap<u32, DVec3>| {
                let shared = of
                    .iter()
                    .filter_map(|(n, a)| piece.get(n).map(|b| a.dot(*b)));
                let (sum, count) = shared.fold((0.0, 0usize), |(s, c), d| (s + d, c + 1));
                count > 1 && sum > SMOOTH * count as f64
            };
            let (joined, rest): (Vec<_>, Vec<_>) = pieces.into_iter().partition(|p| goes_on(&p.1));
            pieces = rest;
            let mut whole = (vec![face], of.iter().copied().collect::<BTreeMap<_, _>>());
            for (faces, nodes) in joined {
                whole.0.extend(faces);
                whole.1.extend(nodes);
            }
            pieces.push(whole);
        }
        out.extend(pieces.into_iter().map(|p| (body, p.0)));
    }
    Ok(out)
}

/// The place on `faces` of `solid` nearest to `p`.
fn foot(solid: &Solid, faces: &[FaceId], p: DVec3) -> Option<DVec3> {
    let feet = faces.iter().map(|&f| solid.faces[f].surface.closest(p).1);
    feet.min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
}

/// The distance from each node of `from` to the surfaces of `to` along its
/// normal, as the shapes are; below zero they overlap. `mesh` is that of
/// the body of `from`.
pub(super) fn gaps(bodies: &[Body], mesh: &Mesh, from: &Group, to: &Group) -> BTreeMap<u32, f64> {
    let [own, solid] = [from, to].map(|g| bodies[g.body].solid);
    let mut out = BTreeMap::new();
    for (&n, &normal) in &from.normals {
        let p = DVec3::from(mesh.nodes[n as usize]);
        // A middle node may stand on the chord of a coarse round edge, or halfway
        // to it, so that its element does not fold: as deep inside as many a gap
        // is wide.
        let p = foot(own, &from.faces, p).unwrap_or(p);
        if let Some(q) = foot(solid, &to.faces, p) {
            let gap = (q - p).dot(DVec3::from(normal));
            out.insert(n, if gap.abs() < TOUCHES { 0.0 } else { gap });
        }
    }
    out
}

/// The least distance between the nodes of two groups, for a message.
pub(super) fn distance(a: (&Mesh, &Group), b: (&Mesh, &Group)) -> f64 {
    let places = |(mesh, g): (&Mesh, &Group)| -> Vec<DVec3> {
        let on_faces = g.faces.iter().filter_map(|f| nodes(mesh, *f).ok());
        on_faces
            .flatten()
            .map(|n| DVec3::from(mesh.nodes[*n as usize]))
            .collect()
    };
    let (a, b) = (places(a), places(b));
    a.iter()
        .flat_map(|p| b.iter().map(|q| p.distance_squared(*q)))
        .fold(f64::MAX, f64::min)
        .sqrt()
}
