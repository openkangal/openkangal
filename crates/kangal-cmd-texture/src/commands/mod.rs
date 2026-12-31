// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of Generative Texture and the block editor.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod from_mesh;
pub mod gen_texture;
pub mod texture_solid;

pub use from_mesh::{AlignMesh, CurveOnMesh, FitToMesh, MeshDeviation, PatchFromMesh, PullToMesh};
pub use gen_texture::{GenTextureCommand, GtTool, MeshConvertCommand};
#[allow(unused_imports)] // The shared commands, reached as `crate::commands::...`.
pub use kangal_cmd_base::commands::*;
pub use texture_solid::SolidConversionCommand;
