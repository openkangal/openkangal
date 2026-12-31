// SPDX-License-Identifier: AGPL-3.0-or-later
//! The search over whole skins, one for all engines: `grid.rs` finds what is
//! near a place, `own.rs` which parts of one body can come to touch each other.
//! Design: `docs/design/mesh-connections.md`, "A body that touches itself".

mod grid;
mod own;

pub use grid::{nearest, Bounds, Grid};
pub use own::OwnSkin;

/// A triangle of a skin, outwards, by the numbers of its nodes.
pub type Facet = [u32; 3];
