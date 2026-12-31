// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketches (docs/design/core-split.md): their elements and constraints,
//! solving them, the curves of the plane, and the names other layers refer to
//! geometry by ([`refs`], [`naming`], [`picking`]). It knows of no document:
//! `kangal-model` puts sketches on planes and builds from them.

pub mod constrain;
pub mod curve_offset;
pub mod curve_steps;
pub mod formula_curve;
pub mod geom2;
pub mod link;
pub mod naming;
pub mod picking;
pub mod refs;
mod seen;
pub mod sketch;
pub mod sketch_label;
pub mod sketch_pattern;
pub mod spline;
pub mod text_outline;
pub mod tidy_sizes;
