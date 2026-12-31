// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound that a swinging skin sends into the open: only the skin is meshed,
//! the space around it has no elements and no end. The pressure on the skin
//! follows from an integral equation over it, and from that the pressure at
//! any point, the power and the pattern of the directions. Design:
//! `docs/design/sound.md`, "Into the open".
//!
//! Velocities count positive out of the body, into the fluid; one value for
//! each triangle.

mod ball;
mod cluster;
mod compressed;
mod equation;
mod incoming;
mod influence;
mod low_rank;
mod outside;
mod piece;
mod pushed;
mod skin;
mod transfer;

pub use ball::{ball, disc, ring, Surface};
pub use equation::pressures;
pub use incoming::{from_all, waves_needed, Thrown, Wave};
pub use outside::{inside, Radiator};
pub use piece::Piece;
pub use skin::{Around, Skin, GOOD, LEAST};
pub use transfer::{Swing, Transfer};
