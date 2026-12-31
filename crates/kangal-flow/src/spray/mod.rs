// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains and drops that act on what carries them: they push, warm and wet the gas, dry,
//! break and join, run down the walls as a film and eat them away
//! (docs/design/flow-sprays.md). The ways themselves are those of `read/tracks/`.

mod breaking;
mod cargo;
mod crowd;
mod drying;
mod film;
mod nozzle;
mod pass;
mod wear;

pub use breaking::{falls_apart, sheds, Sheds};
pub use crowd::Crowd;
pub use drying::{Dries, Gaseous, Liquid, Vapour};
pub use film::{running, wall_spots, Film, WallSpot, Wetting};
pub use nozzle::{Nozzle, NozzleShape};
pub use pass::{Fed, Manner, Parcel, Spray, Warmth, Way};
pub use wear::Wear;

#[cfg(test)]
#[path = "../spray_tests.rs"]
mod tests;
