// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smooth skins from a coarse cage of faces (docs/design/cage.md): one pulls
//! faces, edges and points of the cage, an exact skin of B-spline faces
//! follows. No window, no documents.
//!
//! | File | What |
//! |---|---|
//! | `cage.rs` | the cage and the rules every one keeps |
//! | `mesh.rs` | one refinement, what stands round a point, the place a point comes to |
//! | `net.rs` | the control points of a rectangle of faces |
//! | `skin.rs` | which faces become which patches, rings round odd corners |
//! | `sew.rs` | the patches as one body, joined by the numbers of their edges |
//! | `edit.rs` | push out, cut a loop, bridge, fill, weld, delete, mirror |
//! | `start.rs` | a box, a ball, a tube, an outline to begin with |
//! | `through.rs` | the skin at the points of the cage, and through given ones |
//! | `fit.rs` | a closed cage drawn to a given skin |

mod cage;
mod edit;
mod fit;
mod mesh;
mod net;
mod sew;
mod skin;
mod start;
mod through;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_edit;

pub use cage::{Cage, CageError, Crease, ENDLESS};
pub use edit::{bridge, cut_loop, delete, fill, mirrored, push_out, weld, LoopAt};
pub use fit::{drawn_to, off, Off, MOST_FITTED};
pub use skin::{skin, Skin, MOST_ROUNDS};
pub use start::{ball, block, outline, tube};
pub use through::{on_skin, pull, through_points};
