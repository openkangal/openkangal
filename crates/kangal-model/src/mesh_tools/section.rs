// SPDX-License-Identifier: AGPL-3.0-or-later
//! Intersection of a mesh with a plane (docs/design/mesh-fit.md, *Section*):
//! lines and arcs that a sketch can project.

use super::MeshInput;
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::wireframe::{plane, BodyOf, Intersection};
use kangal_kernel::curve::{Circle, Curve, Line};
use kangal_kernel::geom::Plane;
use kangal_kernel::wireframe::Piece;
use kangal_mesh::section::outline::{outline, Piece as Flat};
use kangal_mesh::section::section;

/// The mesh `r` stands for.
pub fn mesh_of(doc: &Document, built: &Build, r: &Reference) -> Option<MeshInput> {
    match r {
        Reference::Plane(id) => MeshInput::of(doc, built, *id),
        _ => None,
    }
}

/// The curves of an Intersection one side of which is a mesh; `None` when
/// neither is.
pub(crate) fn intersection(
    doc: &Document,
    built: &Build,
    def: &Intersection,
    body_of: BodyOf,
) -> Option<Result<Vec<Piece>, Failure>> {
    let side = |r| mesh_of(doc, built, r);
    let (mesh, other) = match (side(&def.first), side(&def.second)) {
        (None, None) => return None,
        (Some(_), Some(_)) => return Some(Err("err_gsd_isect_mesh".into())),
        (Some(m), None) => (m, &def.second),
        (None, Some(m)) => (m, &def.first),
    };
    let on = match plane(doc, built, body_of, other) {
        Ok(p) => p,
        Err(_) => return Some(Err("err_gsd_isect_mesh".into())),
    };
    Some(curves(&mesh, &on))
}

fn curves(mesh: &MeshInput, on: &Plane) -> Result<Vec<Piece>, Failure> {
    // The skin knows the noise and the gaps of the mesh.
    let skin = super::skin(mesh).ok_or("err_gt_mesh_empty")?;
    let tolerance = (4.0 * skin.noise).max(1e-4 * skin.size);
    let (points, triangles) = mesh.parts();
    let chains = section(&points, triangles, [on.origin, on.x, on.y], 1.5 * skin.gap);
    let pieces: Vec<Piece> = (chains.iter())
        .filter(|c| c.length() > 8.0 * tolerance)
        .flat_map(|c| outline(c, tolerance))
        .map(|p| lifted(&p, on))
        .collect();
    if pieces.is_empty() {
        return Err("err_gsd_no_result".into());
    }
    Ok(pieces)
}

fn lifted(piece: &Flat, on: &Plane) -> Piece {
    match *piece {
        Flat::Line(ends) => {
            let [a, b] = ends.map(|p| on.point(p, 0.0));
            (Curve::Line(Line::through(a, b)), [0.0, a.distance(b)])
        }
        Flat::Arc { center, ends, turn } => {
            let middle = on.point(center, 0.0);
            let out = on.point(ends[0], 0.0) - middle;
            let x = out.normalize_or_zero();
            let circle = Circle {
                center: middle,
                x,
                y: on.normal().cross(x) * turn.signum(),
                radius: out.length(),
            };
            (Curve::Circle(circle), [0.0, turn.abs()])
        }
    }
}

/// Is feature `id` a mesh a section can be cut from?
pub fn is_mesh(doc: &Document, built: &Build, id: FeatureId) -> bool {
    MeshInput::of(doc, built, id).is_some()
}
