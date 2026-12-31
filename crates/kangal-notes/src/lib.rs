// SPDX-License-Identifier: AGPL-3.0-or-later
//! Notes on a part in space: sizes, tolerance frames, datums, surface
//! textures and texts, the planes they are written in, and whether a frame
//! says something that can be measured (docs/design/part-notes.md). A part
//! stores them; a drawing takes them over.

mod characteristic;
pub mod frame_check;
pub mod motions;
mod note;
pub mod sight;

pub use characteristic::{Characteristic, DatumRef, Material};
pub use note::{Note, NoteKind, NotePlane, NoteTable};
