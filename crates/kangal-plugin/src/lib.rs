// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plugins (docs/design/plugins.md): a folder with a description,
//! `plugin.json`, and scripts. A plugin adds commands with dialogs, blocks
//! for Artisan, tables and materials. It reaches the program only through
//! the functions of its scripts, does what its user agreed to, and leaves the
//! document as it was when it fails.

mod block_script;
mod blocks;
mod command;
mod computing;
mod describe;
#[cfg(not(target_arch = "wasm32"))]
pub mod folder;
mod icon;
mod loaded;
mod manifest;
mod materials;
mod module;
mod rows;
mod state;
mod when;

pub use loaded::{all, start, Files, Found, Loaded};
pub use manifest::{Manifest, FILE, VERSION};
pub use materials::read_materials;
pub use state::{is_on, set_on, take_change, wants_again};

/// Where the front end keeps the text of [`take_change`] among the user's
/// preferences.
pub const STATE_KEY: &str = "plugins";

/// Texts that live as long as the program: plugins are read once, when it
/// starts.
pub(crate) fn keep(text: impl Into<String>) -> &'static str {
    Box::leak(text.into().into_boxed_str())
}
