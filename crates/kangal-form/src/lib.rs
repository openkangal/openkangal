// SPDX-License-Identifier: AGPL-3.0-or-later
//! Form finding: shapes that follow from forces (docs/design/form-finding.md).
//!
//! - [`Net`]: a mesh of triangles laid between boundary curves, given as
//!   rows of points: between two curves ([`Net::between`]), inside four
//!   ([`Net::inside`]) or inside a closed one ([`Net::within`]).
//! - [`film`]: a soap film or a tensile membrane, with a tension that may
//!   differ along two directions, a pressure on one side and cables along
//!   free edges.
//! - [`hang`]: a net that hangs under its own weight with a given rise;
//!   turned over it is a shell in pure compression.
//!
//! The result is a [`Found`]: the net with its area and the forces in it.
//! Nets keep their rows and columns ([`Net::rows`]), so a surface can be
//! fitted through them.
//!
//! [`hand`] has formulas to check a shape with.
//!
//! Units: whatever length and force the caller uses; tensions are force per
//! length, pressures and weights force per area.

mod equilibrium;
mod film;
mod forces;
pub mod hand;
mod hang;
mod lay;
mod net;

pub use film::{film, Cable, Film, Tension};
pub use forces::Forces;
pub use hang::{hang, Hanging};
pub use net::{Found, Net, NetError};
