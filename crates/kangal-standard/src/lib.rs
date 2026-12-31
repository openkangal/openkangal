// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard parts (docs/design/standard-parts.md): families of screws, nuts,
//! washers, stand-offs, rivets, inserts, pins, rings, keys, bearings, seals, profiles and springs, each
//! size with its data and its exact solid.
//!
//! [`catalogue`] lists the families and finds them by words; a [`Choice`]
//! (family, size, length, class) gives its data ([`data`]) and its shape
//! ([`shape()`]). Lengths in mm, forces in N, stresses in MPa.

pub mod catalogue;
pub mod clearance;
mod families;
pub mod family;
pub mod iso286;
pub mod material;
pub mod part;
pub mod search;
pub mod shape;
mod short_name;
pub mod size_number;
pub mod strength;
#[cfg(test)]
mod tests;
pub mod thread;
pub mod tightening;
pub mod weld;

pub use catalogue::{data, mass, shape};
pub use families::{section, sections};
pub use family::{About, Choice, Family, Group, Input, Lengths, Refusal, Source, ThreadLook};
pub use part::{Data, Dimension, Matching, Reach, RollingRow, Seat, ThreadRun};
pub use search::find;
pub use shape::Shape;
pub use short_name::{is_designation, short_name};
