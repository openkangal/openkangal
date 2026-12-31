// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electromagnetic waves on bodies of metal in the open: only their skins are
//! meshed, the air around them has no elements and no end.
//!
//! * [`Skin`]: the triangles, with one unknown current for each edge.
//! * [`currents`]: what small antennas beside the body make flow on it;
//!   [`Around`] gives the field and the power that is sent.
//! * [`own_shapes`]: the currents a body has by itself.
//!
//! **Units**: mm, V, A, W; a wave number in 1/mm, a current on a skin in A/mm, a
//! field in V/mm and A/mm. All that swings goes with `exp(jωt)` and is an
//! amplitude; powers are means over a period.
//!
//! Design: `docs/design/waves-on-bodies.md`.

mod around;
mod element;
mod equation;
mod error;
mod flat;
mod ground;
mod means;
mod shapes;
mod skin;
mod solve;

pub use around::{Around, Sent};
pub use element::{alone, Element, SmallAntenna};
pub use error::SkinError;
pub use faer::c64;
pub use ground::Ground;
pub use shapes::{own_shapes, OwnShape, MOST_FOR_SHAPES};
pub use skin::{Skin, Triangle};
pub use solve::{currents, heard, held_out, Case};

/// Full matrices of more unknowns than this take too much memory: 1.6 GB.
pub const MOST_EDGES: usize = 10_000;
/// Edges in the length of a wave from which on the answer is sharp, and below
/// which it is not to be trusted.
pub const SHARP: f64 = 15.0;
pub const LEAST: f64 = 8.0;
/// Edges this much shorter than a wave lose digits: such bodies are for the
/// studies of fields that change slowly.
pub const TOO_FINE: f64 = 1000.0;
