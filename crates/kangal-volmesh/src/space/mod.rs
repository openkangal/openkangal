// SPDX-License-Identifier: AGPL-3.0-or-later
//! One mesh of several solids and of the room around them, for fields that
//! do not stop at the skin of a body (electric and magnetic ones). Elements
//! of neighbouring bodies and of the room share their nodes, also where
//! bodies touch.
//!
//! 1. The faces of every body are meshed as for a mesh of its own
//!    ([`crate::surface_mesh`]); of points of touching bodies that nearly
//!    coincide one is kept ([`samples`]).
//! 2. The room gets points on its outside ([`room`], [`outside`]), all else a
//!    grid that grows away from the bodies ([`grid`]).
//! 3. Their Delaunay tetrahedra are repaired until the surfaces are made of
//!    element faces ([`repair`]), and moved for a better shape in between
//!    ([`build`]).
//! 4. Every element belongs to the body it lies in, or to the room
//!    ([`finish`]).
//!
//! Elements have straight edges; their nodes lie on the exact surfaces.
//! Design: `docs/design/electro.md`, "The mesh".

mod build;
mod finish;
mod grid;
pub(crate) mod near;
mod outside;
mod repair;
mod room;
mod samples;
mod shape;

pub use room::{OuterSide, Room};

use crate::{MeshError, MeshOptions, SizePoint};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};

/// A body with the sizes its faces are meshed with.
pub struct SpaceBody<'a> {
    pub name: &'a str,
    pub solid: &'a Solid,
    pub options: MeshOptions,
}

/// How the elements between the bodies are.
#[derive(Clone, Debug)]
pub struct SpaceOptions {
    /// Growth of the size for each unit of distance from a body.
    pub growth: f64,
    /// The largest size in the room. Inside a body its own size holds.
    pub largest: f64,
    /// Surfaces of two bodies this close touch.
    pub touch: f64,
    /// Smaller sizes at places, as an error estimate asks for them.
    pub points: Vec<SizePoint>,
    /// Refuse to create more nodes than this.
    pub max_nodes: usize,
    pub stop: Option<fn() -> bool>,
}

/// A triangle on a face of a body, anticlockwise seen from outside of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinTriangle {
    pub nodes: [u32; 3],
    pub face: FaceId,
}

/// A triangle on the outside of the room, anticlockwise seen from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OuterTriangle {
    pub nodes: [u32; 3],
    pub side: OuterSide,
}

/// The mesh of bodies and room.
#[derive(Clone, Debug, Default)]
pub struct SpaceMesh {
    pub nodes: Vec<DVec3>,
    /// Positively oriented.
    pub tets: Vec<[u32; 4]>,
    /// Of each element: 0 the room, else the number of the body and one.
    pub region: Vec<u32>,
    /// The skin of each body.
    pub skins: Vec<Vec<SkinTriangle>>,
    pub outer: Vec<OuterTriangle>,
    /// What did not go as it should, in plain words.
    pub notes: Vec<String>,
}

/// Meshes `bodies` and the `room` they lie in. No body may reach out of it.
pub fn mesh_space(
    bodies: &[SpaceBody],
    room: &Room,
    opts: &SpaceOptions,
) -> Result<SpaceMesh, MeshError> {
    if bodies.is_empty() {
        return Err(MeshError::BadInput("no body was given".into()));
    }
    room.check().map_err(MeshError::BadInput)?;
    let shapes = shape::prepare(bodies)?;
    let finer = with_points(bodies, &shapes, opts);
    let sampled = samples::of_bodies(&finer, &shapes, opts)?;
    build::Builder::new(&shapes, room, opts, sampled)?.run()
}

/// The bodies with the points whose sizes reach their skins.
fn with_points<'a>(
    bodies: &[SpaceBody<'a>],
    shapes: &[shape::BodyShape],
    opts: &SpaceOptions,
) -> Vec<SpaceBody<'a>> {
    let own = bodies.iter().zip(shapes).map(|(b, shape)| {
        let mut options = b.options.clone();
        let near = |p: &&SizePoint| shape.beside(p.at, p.radius + p.size);
        options.points.extend(opts.points.iter().filter(near));
        SpaceBody {
            name: b.name,
            solid: b.solid,
            options,
        }
    });
    own.collect()
}

#[cfg(test)]
#[path = "space_tests.rs"]
mod tests;
