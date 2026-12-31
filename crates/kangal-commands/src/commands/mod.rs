// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every command, from the crates of the workbenches (`kangal-cmd-...`), under one
//! name; and which command opens to edit a feature.

mod open_feature;

#[cfg(feature = "analysis")]
pub use kangal_cmd_analysis::commands::*;
#[cfg(feature = "assembly")]
pub use kangal_cmd_assembly::commands::*;
#[cfg(feature = "drafting")]
pub use kangal_cmd_drafting::commands::*;
pub use kangal_cmd_general::commands::*;
#[cfg(feature = "part")]
pub use kangal_cmd_part::commands::*;
pub use kangal_cmd_sketch::commands::*;
#[cfg(feature = "surface")]
pub use kangal_cmd_surface::commands::*;
#[cfg(feature = "texture")]
pub use kangal_cmd_texture::commands::*;
pub(crate) use open_feature::open_feature;

pub use crate::command::create;
