// SPDX-License-Identifier: AGPL-3.0-or-later
//! Radiation between faces that see each other. Every surface sends out and
//! throws back heat evenly to all sides and alike at all wave lengths (grey
//! and diffuse), and what lies between does not take part.
//!
//! [`facets`] cuts the faces into flat triangles and groups them to patches,
//! [`view`] finds how much each patch sees of each other one ([`lambert`]:
//! from a point, [`rays`]: past what stands between, [`mirrors`]: in planes
//! of symmetry), [`exchange`] follows the heat thrown to and fro, and
//! [`enclosure`] brings it into the equations.
//! [`sight`] gives the views of plain triangles to others, as the walls of a flow.
//! Design: `docs/design/heat.md`, "Radiation between faces".

mod enclosure;
mod exchange;
mod facets;
mod lambert;
mod mirrors;
mod model;
mod rays;
mod sight;
mod view;

pub(crate) use enclosure::{Coupling, EnclosurePart};
pub use model::{Enclosure, Mirror, Radiator};
pub use sight::{sight, Shadows, Sight, Sighted};

#[cfg(test)]
#[path = "view_tests.rs"]
mod view_tests;
