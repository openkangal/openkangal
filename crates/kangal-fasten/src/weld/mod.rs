// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seams and spot welds: from the forces along a seam to the stress in its
//! throat and its utilisation. Design: `docs/design/fastening.md`, "Welds".

mod life;
mod seam;
mod spot;
mod strength;
#[cfg(test)]
mod tests;

pub use life::{seam_life, stresses_of, SeamClasses, SeamLife, ACROSS, ALONG};
pub use seam::{resultant, stations, Forces, Frame, Resultant, Seam, SeamKind, Throat};
pub use spot::{Spot, SpotForces, SpotSheet};
pub use strength::{judge_seam, SeamRule, SeamVerdict};
