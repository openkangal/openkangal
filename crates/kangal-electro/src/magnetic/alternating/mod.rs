// SPDX-License-Identifier: AGPL-3.0-or-later
//! Currents that alternate at one frequency, and those they drive in the
//! metal around them.
//!
//! `curl (ν curl A) + jω σ (A - Σ u e) = J`: in metal the electric field is
//! `E = -jω (A - Σ u e)`, with no other potential, so `A` counts there with
//! its gradients. `e` is the field of 1 V between the ends of a solid
//! conductor, or once around it, and `jω u` the voltage that lets the given
//! current flow. Outside of metal the tree of the steady field is used.
//!
//! **All values are effective ones** (the largest of a swing over √2), in two
//! parts: in step with a current of 0°, and a quarter of a turn before it.

mod circuits;
mod core;
mod drives;
mod ends;
mod faces;
mod judge;
mod mistakes;
mod model;
mod result;
mod solve;
mod system;
mod wound;

pub use circuits::{Circuit, CircuitState, Member};
pub use core::{peak, CoreLoss};
pub use drives::field_of_ring;
pub use ends::{solid_drives, Ends};
pub use faces::{BySkin, Coat};
pub use judge::{skin_depth, skins, SkinMesh};
pub use mistakes::alternating_mistakes;
pub use model::{AlternatingModel, Drive, DriveWay, Sheets, SolidDrive};
pub use result::{AlternatingState, Phasor};
pub use solve::{solve_alternating, solve_alternating_on};
pub use wound::{RoundWire, DENSEST};
