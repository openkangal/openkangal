// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound in and around the solids of an analysis: what `kangal-sound` needs of
//! them (docs/design/sound.md).

mod elastic;
mod sending;
mod space;

pub use elastic::Swung;
pub use sending::{moved_out, skin_mesh};
pub use space::{sides_on, sound_error, space_of};
