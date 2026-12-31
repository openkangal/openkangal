// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres wound on round bodies ([`Band`], [`patterns`], [`Netting`]), and resin that
//! cures ([`Rate`], [`cured`]) and closes corners ([`Corner`]).
//!
//! Units: mm, MPa, K, s, angles in rad unless a name says degrees; the cure is in SI
//! units but for lengths. Design: `docs/design/winding-and-curing.md`.

mod band;
mod corner;
mod error;
mod netting;
mod pattern;
mod plate;
mod rate;
mod turn;

pub use band::Band;
pub use corner::{ply_shrinks, Corner};
pub use error::WoundError;
pub use netting::Netting;
pub use pattern::{bands_needed, patterns, Pattern};
pub use plate::{cured, Cured, Moment, Oven, Plate, Set};
pub use rate::{Glass, Rate};
pub use turn::{grip, on_cylinder, End};
