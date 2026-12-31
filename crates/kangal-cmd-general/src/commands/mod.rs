// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of what every workbench has: files, tree, properties, parameters, measuring, options.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod compare_shapes;
pub mod compare_sheets;
pub mod compare_view;
pub mod document_units;
pub mod export;
pub mod export_drawings;
pub mod file_management;
pub mod formula;
pub mod inertia;
pub mod knowledge;
pub mod material_test;
pub mod measure;
pub mod mend_picks;
pub mod mesh_import;
pub mod object_properties;
pub mod open_parts;
pub mod options;
pub mod organise;
pub mod overview;
pub mod paste_special;
pub mod properties;
pub mod replace;
pub mod template;
pub mod tree_ops;
pub mod vault;
pub mod vault_stages;
pub mod view;
pub mod zoom_area;

#[allow(unused_imports)] // The shared commands, reached as `crate::commands::...`.
pub use kangal_cmd_base::commands::*;
pub use object_properties::{ObjectProperties, TYPES as LINE_TYPES, WIDTHS as LINE_WIDTHS};
