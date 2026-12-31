// SPDX-License-Identifier: AGPL-3.0-or-later
//! Modelling tolerances (docs/design/kernel.md §4).
//!
//! The kernel has **one global modelling tolerance**, far above floating-point
//! rounding (about 1e-12 relative) and far below anything a user can model, so
//! every test and every operation judges alike. An edge that lies farther off
//! its faces, as in files of other programs, carries its own gap
//! ([`crate::brep::Edge::gap`]).

/// Two points closer than this (model units, millimetres) are the same point.
/// Vertices lie on their edges' curves and edges on their faces' surfaces
/// within this distance; no edge is shorter than it.
pub const LINEAR: f64 = 1e-6;

/// Parameter-space and direction comparisons: unit vectors are unit, frames
/// orthogonal, and parameters equal, within this.
pub const PARAM: f64 = 1e-9;

/// Two parameter-plane points of a loop are the same point when their
/// coordinates differ by less than this (radians or millimetres). Only used to
/// decide whether a loop closes in the parameter plane, where a failure is off
/// by a whole period.
pub const CLOSE: f64 = 1e-6;

/// Two directions closer than this angle (radians) are parallel: parallel
/// axes, parallel normals (tangent surfaces), a plane containing a direction.
/// `LINEAR / ANGULAR` = 1 m: over a part of that size an angular error within
/// `ANGULAR` stays within `LINEAR`. Used by the intersections
/// (docs/design/intersections.md).
pub const ANGULAR: f64 = 1e-9;

/// The model space: every coordinate of model geometry is smaller than this
/// (mm, 1 km). Unbounded curves (lines) are intersected only inside the ball
/// of radius `√3 · MODEL_SIZE` around the world origin, so every computation
/// is bounded. `LINEAR / MODEL_SIZE` = 1e-12 is near the limit of `f64`.
pub const MODEL_SIZE: f64 = 1e6;
