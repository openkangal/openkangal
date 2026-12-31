// SPDX-License-Identifier: AGPL-3.0-or-later
//! Things that float (docs/design/floating.md): a closed skin of triangles cut at the water,
//! the place at which it rests, the arm that turns it back when it heels, with loose liquid in
//! its tanks, and how still water bends it. Beside it waves, what they do to a slender pile and
//! to any round bar, and a line that lies partly on the ground.
//!
//! A craft is in any units that fit together: lengths, masses, and densities as a mass in a
//! cube of the length. Waves, piles and lines are in m, s, kg and N.

mod bend;
mod craft;
mod curve;
pub mod line;
pub mod pile;
pub mod sea;
mod skin;
pub mod train;

#[cfg(test)]
mod tests;

pub use bend::{bending, Loaded, Station};
pub use craft::{Craft, Rest, Tank};
pub use curve::{Arm, Heeling};
pub use skin::{axes_of, Below, Skin};

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatError {
    /// The skin has a hole: water would come in.
    Open,
    /// It weighs more than the water its whole skin drives away.
    Sinks,
    /// A tank holds more than its room, or a mass or density is no number.
    BadInput,
    /// The rounds found no rest place.
    NoRest,
}
