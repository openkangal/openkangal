// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs of pipe from point to point, and how far a hose is twisted. Design:
//! `docs/design/pipes.md`.
//!
//! * `walk.rs`: a run gone along once: elbows, pieces, welds, what is bought.
//! * `fall.rs`: a run that falls, and the elbows it then needs.
//! * `bars.rs`: pieces cut from bars of one length.
//! * `holders.rs`: where a run is held.
//! * `twist.rs`: a direction carried along a line without turning.
//!
//! Units: mm and rad.

mod bars;
mod fall;
mod holders;
mod twist;
mod walk;

pub use bars::{laid, Bar};
pub use fall::{falling, nearest_elbow};
pub use holders::{holders, Held, Holder};
pub use twist::{carried, twist};
pub use walk::{Corner, Counts, Disc, End, Fault, Item, Piece, Run, Spot, Walked};
