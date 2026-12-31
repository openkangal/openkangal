// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls by their distance: triangles of a part, and simple shapes.

mod iced;
mod plugged;
mod repeated;
mod shapes;
mod tree;
mod triangles;

pub use iced::{Iced, WallLayer};
pub use plugged::{ClosedGap, Plugged};
pub use repeated::Repeated;
pub use shapes::{Ball, Block, Bore, Joined, NoWalls, Rod};
pub(crate) use tree::Tree;
pub use triangles::Triangles;

#[cfg(test)]
#[path = "../walls_tests.rs"]
mod tests;
