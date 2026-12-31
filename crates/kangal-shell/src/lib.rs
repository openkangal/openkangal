// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin parts: shells of three- and four-sided elements, beams with sections,
//! and both joined with solids in one model.
//!
//! A [`Model`] has points, shells with their [`Layers`], beams with their
//! [`Bar`]s, solids as meshes of `kangal-field`, and links between points. It is
//! solved at rest ([`Model::rest`]), for its vibrations ([`Model::vibrate`])
//! and for the load that makes it buckle ([`Model::buckle`]). [`Solid view`]
//! turns results into a volume mesh with fields, so that everything made for
//! solids works for them.
//!
//! No documents and no geometry kernel; units are the caller's, as long as
//! they fit together. Design: `docs/design/shells-and-beams.md`.
//!
//! [`Solid view`]: view

mod append;
mod beam;
mod bend;
mod buckle;
pub mod cases;
mod element;
pub mod far;
pub mod grid;
pub mod hand;
mod hinge;
mod join;
mod layers;
mod matrices;
mod meshed;
mod model;
mod parts;
pub mod pipe;
mod pressed;
mod profile;
mod quad;
mod rails;
mod rest;
mod result;
mod smooth;
mod springs;
mod straight;
mod system;
mod tri;
mod twist;
mod verdict;
mod vibrate;
pub mod view;
mod warp;

pub use append::Start;
pub use beam::{Bar, BeamForces, Warp};
pub use bend::Bend;
pub use buckle::{Buckled, BucklingMode};
pub use element::Frame;
pub use hinge::{Hinge, Let};

pub use join::{edge_to_places, places_to_edge, point_to_places, Joint};
pub use layers::{InPlane, Layer, Layers, Ply, Side, Stiffness};
pub use meshed::meshed_section;
pub use model::{
    Beam, Hold, Link, Load, Model, Place, Rail, Shell, ShellError, Solid, TURN_X, TURN_Y, TURN_Z,
    X, Y, Z,
};
pub use pressed::SolidPressure;
pub use profile::{Profile, Section};
pub use rest::Rest;
pub use result::{equivalent, CornerStrains, ShellState};
pub use springs::Spring;
pub use verdict::{Remark, Verdict};
pub use vibrate::{Mode, Vibrations};

#[cfg(test)]
mod tests;
