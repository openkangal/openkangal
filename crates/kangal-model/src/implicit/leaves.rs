// SPDX-License-Identifier: AGPL-3.0-or-later
//! The leaves of a feature's expression, bound at the update: the distances
//! of its inputs, of the faces a grade measures from and of what a fill keeps
//! out, and the values of a grading line ([`super::DERIVED`]).

use super::grid_mesh::MeshInput;
use super::{
    keep_leaf_name, leaf_key, leaf_name, made_of, raw, Grade, ImplicitBody, LeafSource, Made,
    FACES_LEAF, KEEP_FACES_LEAF, SKIN_FACES_LEAF,
};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind};
use glam::DVec3;
use kangal_implicit::{DistanceLeaf, Graph};
use std::sync::Arc;

/// A leaf bound to an input that is not yet known: taken in place by the
/// expression of an implicit input ([`Graph::import`]).
#[derive(Debug)]
pub(super) struct Slot(pub(super) String);

impl DistanceLeaf for Slot {
    fn name(&self) -> &str {
        &self.0
    }

    fn kind(&self) -> kangal_implicit::DistanceKind {
        kangal_implicit::DistanceKind::Field
    }

    fn eval(&self, _p: DVec3) -> f64 {
        f64::NAN
    }
}

/// One input as the expression reads it.
pub(super) enum Input {
    Leaf(Arc<kangal_implicit::BrepDistance>, Arc<Body>),
    Field(Arc<Made>),
    /// Only for a Voxel Grid, which makes distances of it.
    Mesh(MeshInput),
}

/// The distance from no face: a `Faces` grade over an implicit input, or
/// with nothing selected, is the far value everywhere (and a keep-out by
/// faces keeps nothing).
#[derive(Debug)]
struct NoFaces(&'static str);

impl DistanceLeaf for NoFaces {
    fn name(&self) -> &str {
        self.0
    }

    fn kind(&self) -> kangal_implicit::DistanceKind {
        kangal_implicit::DistanceKind::Bound
    }

    fn eval(&self, _p: DVec3) -> f64 {
        f64::MAX
    }
}

/// Input `i` of a feature, which is `f`; a mesh only when the feature `samples`
/// it.
pub(super) fn input(
    doc: &Document,
    out: &Build,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
    i: usize,
    f: FeatureId,
    samples: bool,
) -> Result<Input, Failure> {
    if samples {
        if let Some(mesh) = MeshInput::of(doc, out, f) {
            return Ok(Input::Mesh(mesh));
        }
    }
    match doc.feature(f).map(|x| &x.kind) {
        None => Err("err_ref_missing".into()),
        Some(FeatureKind::Implicit(_)) => {
            let m = made_of(out, f).ok_or_else(|| Failure::from("err_ref_missing"))?;
            m.whole().map(|()| Input::Field(m))
        }
        Some(FeatureKind::MeshConversion(_) | FeatureKind::Mesh(_)) => {
            Err("err_gt_mesh_input".into())
        }
        // A graph that gives a texture (artisan-core.md §20).
        Some(FeatureKind::Artisan(a)) if a.gives_texture() => match made_of(out, f) {
            Some(m) if m.mesh_only => Err("err_gt_mesh_input".into()),
            Some(m) => m.whole().map(|()| Input::Field(m)),
            None => Err("err_ref_missing".into()),
        },
        // A classic feature on a texture: its result, a field unless a mesh
        // boolean made it.
        Some(_) if doc.on_texture(f) => match made_of(out, f) {
            Some(m) if m.mesh_only => Err("err_gt_mesh_input".into()),
            Some(m) => m.whole().map(|()| Input::Field(m)),
            None => Err("err_ref_missing".into()),
        },
        Some(_) => {
            let b = body(f).ok_or_else(|| Failure::from("err_ref_missing"))?;
            if b.solid.faces.is_empty() {
                return Err("err_gt_not_solid".into());
            }
            let leaf = kangal_implicit::BrepDistance::new(leaf_name(i), &b.solid)
                .map_err(|e| raw("err_gt_not_solid", e.to_string()))?;
            Ok(Input::Leaf(Arc::new(leaf), b))
        }
    }
}

/// The leaf `faces0`: the distance from the selected faces of the input
/// body. A face that is gone fails the feature (`err_ref_missing`); no
/// face, or an implicit input, is the far value everywhere.
pub(super) fn faces_leaf(
    data: &ImplicitBody,
    input: Option<&Input>,
) -> Result<Arc<dyn DistanceLeaf>, Failure> {
    if data.grading.thickness != Grade::Faces {
        return Ok(Arc::new(NoFaces(FACES_LEAF)));
    }
    face_distance(FACES_LEAF, &data.grading.faces, input)
}

/// The leaf `skinf`: the distance from the faces of the input body that are
/// not open.
pub(super) fn skin_faces(
    data: &ImplicitBody,
    input: Option<&Input>,
) -> Result<Arc<dyn DistanceLeaf>, Failure> {
    match (data.keep_out.open.is_empty(), input) {
        (false, Some(Input::Leaf(leaf, body))) => {
            let mut skinned = vec![true; body.solid.faces.len()];
            for face in &data.keep_out.open {
                for i in body.resolve_faces(face).map_err(Failure::from)? {
                    skinned[i] = false;
                }
            }
            Ok(Arc::new(kangal_implicit::FaceDistance::new(
                SKIN_FACES_LEAF,
                leaf.shared(),
                skinned,
            )))
        }
        // Faces are chosen of a solid only.
        (false, _) => Err("err_gt_open_faces".into()),
        (true, _) => Ok(Arc::new(NoFaces(SKIN_FACES_LEAF))),
    }
}

/// The distance from `faces` of the input body, as the leaf `name`: a
/// face that is gone fails the feature (`err_ref_missing`); no face, or
/// an implicit input, is `f64::MAX` everywhere.
fn face_distance(
    name: &'static str,
    faces: &[crate::naming::FaceName],
    input: Option<&Input>,
) -> Result<Arc<dyn DistanceLeaf>, Failure> {
    let Some(Input::Leaf(leaf, body)) = input else {
        return Ok(Arc::new(NoFaces(name)));
    };
    if faces.is_empty() {
        return Ok(Arc::new(NoFaces(name)));
    }
    let mut chosen = vec![false; body.solid.faces.len()];
    for face in faces {
        for i in body.resolve_faces(face).map_err(Failure::from)? {
            chosen[i] = true;
        }
    }
    Ok(Arc::new(kangal_implicit::FaceDistance::new(
        name,
        leaf.shared(),
        chosen,
    )))
}

/// The keep-out leaves with the B-rep bodies behind them.
pub(super) type KeepLeaves = (
    Arc<dyn DistanceLeaf>,
    Vec<Arc<dyn DistanceLeaf>>,
    Vec<LeafSource>,
);

/// The leaves of a keep-out: the distance from its faces of the input body
/// (`keepf`), and the signed distance of each of its bodies (`keep0`,
/// ...), from their B-rep. A body that is gone, or has no solid, fails the
/// feature.
pub(super) fn keep_leaves(
    data: &ImplicitBody,
    input: Option<&Input>,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<KeepLeaves, Failure> {
    let faces = face_distance(KEEP_FACES_LEAF, &data.keep_out.faces, input)?;
    let mut bodies: Vec<Arc<dyn DistanceLeaf>> = Vec::new();
    let mut sources = Vec::new();
    for (i, &f) in data.keep_out.bodies.iter().enumerate() {
        let b = body(f).ok_or_else(|| Failure::from("err_ref_missing"))?;
        if b.solid.faces.is_empty() {
            return Err("err_gt_not_solid".into());
        }
        let leaf = Arc::new(
            kangal_implicit::BrepDistance::new(keep_leaf_name(i), &b.solid)
                .map_err(|e| raw("err_gt_not_solid", e.to_string()))?,
        );
        sources.push(LeafSource {
            leaf: leaf_key(&leaf),
            body: b,
        });
        bodies.push(leaf);
    }
    Ok((faces, bodies, sources))
}

/// The values of [`DERIVED`]: the grading direction (a plane's normal, a
/// line, an axis; the part's Z when none is given) and the input's extent
/// along it.
pub(super) fn derived(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    input: Option<&Input>,
) -> Result<[f64; 7], Failure> {
    let body = match input {
        Some(Input::Leaf(_, b)) => Some(b.as_ref()),
        _ => None,
    };
    let dir = match &data.grading.direction {
        None => DVec3::Z,
        Some(r) => crate::transformation::resolve(doc, out, body, None, r)
            .map_err(Failure::from)?
            .direction()
            .and_then(|d| d.try_normalize())
            .ok_or_else(|| Failure::from("err_gt_direction"))?,
    };
    let (lo, hi) = match input {
        Some(Input::Leaf(leaf, _)) => {
            let mut g = Graph::new();
            let n = g.leaf(leaf.clone());
            g.bounds(n)
        }
        Some(Input::Field(m)) => Some(m.bounds),
        Some(Input::Mesh(_)) | None => None,
    }
    .ok_or_else(|| Failure::from("err_gt_unbounded"))?;
    // The extent along `dir`: the box's corners projected.
    let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..8 {
        let c = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        a = a.min(c.dot(dir));
        b = b.max(c.dot(dir));
    }
    let o = dir * a;
    // A body flat across the direction still has a range to grade over.
    let length = (b - a).max(1e-6);
    Ok([dir.x, dir.y, dir.z, o.x, o.y, o.z, length])
}
