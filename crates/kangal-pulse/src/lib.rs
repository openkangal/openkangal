// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electromagnetic waves over time on bricks (K. S. Yee 1966): the electric field stands
//! along the edges of the bricks at whole steps, the magnetic one across their faces at
//! half steps. One pulse tells a whole band of frequencies.
//!
//! * [`Room`]: the fields and one step of them, with materials that carry a current or
//!   follow the field late, metal, mirrors and open ends.
//! * [`through`]: a plane wave that meets a wall of bodies which repeats sideways: what
//!   comes back and what gets through.
//! * [`divided`], [`Stretch`], [`inside`]: the bricks and what they are made of.
//!
//! Nothing here knows solids, documents or a window.
//!
//! **Units**: mm, s, V, A; a conductivity in S/mm. All that swings goes with `exp(jωt)`.
//!
//! Design: `docs/design/waves-over-time.md`.

mod bricks;
mod error;
mod fitted;
mod inside;
mod layer;
mod pulse;
mod room;
mod slabs;
mod slow;
mod stuff;
mod through;

pub use bricks::{divided, Stretch};
pub use error::PulseError;
pub use fitted::fitted;
pub use inside::inside;
pub use pulse::Pulse;
pub use room::{Grid, Room, Side};
pub use stuff::{Rest, Stuff, Wave};
pub use through::{through, Case, Point, Through};

/// The speed of light, mm/s.
pub const LIGHT: f64 = 2.997_924_58e11;
/// The wave impedance of empty space, ohm (CODATA 2018).
pub const Z0: f64 = 376.730_313_668;
