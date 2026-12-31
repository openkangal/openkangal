// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh booleans through manifold-rust (Apache-2.0), a pure Rust port of
//! Manifold: union, difference and intersection of closed 2-manifold
//! meshes, giving a closed 2-manifold (docs/design/implicit-core.md §11).
//!
//! Booleans of implicit bodies are done in the field, before meshing,
//! where they cannot fail; these are for meshes that have no field: an
//! imported or baked mesh with a converted body or a B-rep tessellation.

use crate::body::MeshBody;
use glam::DVec3;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{MeshGL64, OpType};
use std::fmt;

/// Which boolean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshOp {
    Union,
    /// The first minus the second.
    Difference,
    Intersection,
}

/// Why a mesh boolean was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshBooleanError {
    /// An operand is not a closed 2-manifold (`0` first, `1` second), even
    /// after [`crate::make_manifold`].
    NotManifold(usize),
    /// The library refused an operand or the result (its status, in words).
    Failed(String),
}

impl fmt::Display for MeshBooleanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshBooleanError::NotManifold(i) => write!(
                f,
                "the {} mesh is not a closed 2-manifold",
                if *i == 0 { "first" } else { "second" }
            ),
            MeshBooleanError::Failed(s) => write!(f, "the mesh boolean failed: {s}"),
        }
    }
}

impl std::error::Error for MeshBooleanError {}

/// What the library says of a mesh, in words.
fn said(status: manifold_rust::types::Error) -> String {
    use manifold_rust::types::Error;
    match status {
        Error::NonFiniteVertex => "a corner has a number that is infinite or none",
        Error::NotManifold | Error::NotClosed => {
            "it is not closed, or more than two triangles meet at an edge"
        }
        Error::VertexOutOfBounds => "a triangle names a corner that is not there",
        Error::ResultTooLarge => "the result would have too many triangles",
        Error::Cancelled => "stopped",
        _ => "a mesh does not hold together",
    }
    .to_owned()
}

fn to_manifold(mesh: &MeshBody, which: usize) -> Result<Manifold, MeshBooleanError> {
    let mut m = mesh.clone();
    crate::make_manifold(&mut m);
    if !m.topology().is_manifold() {
        return Err(MeshBooleanError::NotManifold(which));
    }
    let gl = MeshGL64 {
        num_prop: 3,
        vert_properties: m.positions.iter().flat_map(|p| [p.x, p.y, p.z]).collect(),
        tri_verts: m.triangles.iter().flatten().map(|&i| i as u64).collect(),
        ..MeshGL64::default()
    };
    let out = Manifold::from_mesh_gl64(&gl);
    match out.status() {
        manifold_rust::types::Error::NoError => Ok(out),
        e => Err(MeshBooleanError::Failed(said(e))),
    }
}

/// `a op b`. Both must be closed (a mesh that only touches itself is
/// repaired first); the result is a closed 2-manifold, maybe empty.
pub fn boolean(a: &MeshBody, b: &MeshBody, op: MeshOp) -> Result<MeshBody, MeshBooleanError> {
    let (ma, mb) = (to_manifold(a, 0)?, to_manifold(b, 1)?);
    let r = ma.boolean(
        &mb,
        match op {
            MeshOp::Union => OpType::Add,
            MeshOp::Difference => OpType::Subtract,
            MeshOp::Intersection => OpType::Intersect,
        },
    );
    if r.status() != manifold_rust::types::Error::NoError {
        return Err(MeshBooleanError::Failed(said(r.status())));
    }
    let gl = r.get_mesh_gl64(-1);
    let stride = (gl.num_prop as usize).max(3);
    let positions = gl
        .vert_properties
        .chunks_exact(stride)
        .map(|v| DVec3::new(v[0], v[1], v[2]))
        .collect();
    let triangles = gl
        .tri_verts
        .chunks_exact(3)
        .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
        .collect();
    Ok(MeshBody {
        positions,
        triangles,
    })
}
