// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of what the commands of several workbenches share: the frame of a feature dialog and of a dress-up, picking a body, a material, an axis.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod absent_rows;
pub mod asm_pick;
pub mod body;
pub mod choices;
pub mod choose_product;
pub mod feature;
pub mod geometrical_set;
pub mod graph_text;
mod keep_place;
pub mod kept_rows;
pub mod material;
pub mod material_window;
pub mod own_body;
pub mod pair_table;
pub mod part_number;
pub mod sketch;
pub mod sketch_positioning;
pub mod sketch_support;
pub mod small_detail;
pub mod standard_chooser;
pub mod table_curve;

pub use choices::{MS_COUPLINGS, PART_TRANSLATION_MODES, ROTATION_MODES};
