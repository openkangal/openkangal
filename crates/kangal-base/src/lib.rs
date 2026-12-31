// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ground of the program (docs/design/core-split.md): small things that
//! every layer uses and that know of no document. `kangal-core` passes them on
//! under names of its own (`kangal_core::i18n`, `kangal_core::progress`, ...).

pub mod base64;
pub mod csv;
pub mod flaw;
pub mod i18n;
pub mod intern;
pub mod numbers;
pub mod places;
pub mod platform;
pub mod price;
pub mod progress;
pub mod progress_bar;
pub mod progress_beside;
pub mod progress_words;
pub mod sha256;
pub mod shared;
pub mod sorting;
pub mod stopwatch;
pub mod text_file;
pub mod unit_system;
pub mod workshop;

/// The name of the program, its file endings, folders and addresses.
pub use kangal_name as name;
