// SPDX-License-Identifier: AGPL-3.0-or-later
//! The operations of the OpenKangal geometry kernel (docs/design/kernel.md):
//! revolved, swept and lofted bodies, fillets, chamfers, shells, drafts,
//! sheets, surfaces, sheet metal, hidden lines. Every operation returns a
//! body that passes its checker or an error.
//!
//! The base they stand on (curves, surfaces, bodies, intersection, booleans,
//! measuring, tessellation) is the crate `kangal-geom`; its modules are passed
//! on here, so `kangal_kernel::brep` and `crate::brep` are the same as
//! `kangal_geom::brep`.

#[cfg(test)]
mod base_tests;
pub mod chamfer;
pub mod closing;
pub mod comb;
pub mod curve_marks;
pub mod curve_offset;
pub mod curve_on_surface;
pub mod defeature;
pub mod deform;
pub mod detail;
pub mod develop;
pub mod draft;
pub mod draw2d;
mod dressup;
pub mod edge_filter;
pub mod face_grid;
pub mod fillet;
pub mod golden;
pub mod gsd_ops;
pub mod gsd_surface;
pub mod gsd_wire;
pub mod heal;
pub mod hlr;
pub mod inner_space;
pub mod judge;
pub mod leave_out;
pub mod loft;
pub mod mesh_solid;
pub mod move_faces;
pub mod point_curve;
#[cfg(test)]
mod point_curve_tests;
pub mod radius_law;
pub mod revolve;
pub mod revolve_merge;
pub mod rib;
pub mod sew;
pub mod sew_surface;
pub mod shading;
pub mod sheet;
pub mod shell;
pub mod simplify;
pub mod stepped;
pub mod stiffener;
pub mod surface_solid;
mod thicken_smooth;
pub mod thickness;
mod tool_reach;
pub mod turned;
pub mod unite_all;
pub mod unroll;
pub mod up_to;
pub mod used_part;
pub mod wall_corners;
#[cfg(test)]
mod wall_corners_tests;
pub mod wire_walk;

pub(crate) use kangal_geom::diag;
#[cfg(test)]
pub(crate) use kangal_geom::testing;
pub use kangal_geom::{
    along, body, boolean, brep, bspline, bvh, check, curve, extents, follow, geom, interrupt,
    intersect, measure, parallel, primitive, prism, profile, recent, revolved_sweep,
    solid_distance, spline, spline_shape, steps, stored, surface, sweep, tess, tess_drawn,
    tess_within, tol, transform, triangle, trim, uv, wireframe,
};
pub use kangal_geom::{
    check_body, check_point, check_sheet, check_solid, check_solid_deep, check_wire, DVec2, DVec3,
    Defect, CIRCLE_SEGMENTS,
};
