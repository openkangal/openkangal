// SPDX-License-Identifier: AGPL-3.0-or-later
//! The base of the OpenKangal kernel (docs/design/kernel.md): curves, surfaces
//! and their intersection, boundary representations with their checkers,
//! profiles and prisms, booleans, measuring and tessellation.
//!
//! Bodies are true boundary representations ([`brep::Solid`]): lumps and
//! shells, faces on analytic surfaces ([`surface`]) bounded by loops of
//! co-edges, edges on analytic curves ([`curve`]), vertices. Besides solids
//! there are open bodies ([`body`]): sheets, wires and points, checked by
//! [`check_sheet`], [`check_wire`] and [`check_point`]. Triangle meshes
//! ([`geom::Mesh`]) are derived from solids by [`tess::tessellate`] for
//! display and picking only.
//!
//! The operations built on it (fillets, shells, drafts, surfaces and the
//! like) are in the crate `kangal-kernel`, which passes all of this on: a
//! change to an operation does not compile this crate again.

pub mod along;
pub mod body;
pub mod boolean;
pub mod brep;
pub mod bspline;
pub mod bvh;
pub mod check;
mod close_edges;
pub mod curve;
pub mod diag;
pub mod extents;
pub mod follow;
pub mod geom;
pub mod interrupt;
pub mod intersect;
mod kept;
pub mod measure;
pub mod parallel;
pub mod primitive;
pub mod prism;
pub mod profile;
pub mod recent;
pub mod revolved_sweep;
pub mod solid_distance;
pub mod spline;
pub mod spline_shape;
pub mod steps;
pub mod stored;
pub mod surface;
pub mod sweep;
pub mod tess;
pub mod tess_drawn;
pub mod tess_within;
#[doc(hidden)]
pub mod testing;
pub mod tol;
pub mod transform;
pub mod triangle;
pub mod trim;
pub mod uv;
pub mod wireframe;

pub use check::{
    check_body, check_point, check_sheet, check_solid, check_solid_deep, check_wire, Defect,
};
pub use glam::{DVec2, DVec3};

/// Number of segments a full circle is approximated with when tessellating.
pub const CIRCLE_SEGMENTS: usize = 64;
