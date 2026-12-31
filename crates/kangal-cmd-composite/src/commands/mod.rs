// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of composite parts.

mod book_sheets;
pub mod calculator;
mod chosen;
mod contours;
pub mod core_sample;
pub mod layup;
pub mod mirrored_layup;
pub mod on_roll;
mod patterns;
pub mod ply_book;
mod section;
pub mod thickness;
mod with_body;
mod words;

pub(crate) use kangal_cmd_base::commands::{feature, own_body};
