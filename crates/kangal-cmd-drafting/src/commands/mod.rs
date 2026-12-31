// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of drawings: views, dimensions, annotations.
//! See `docs/DEVELOPING.md` for how the crates of commands fit together.

pub mod balloon_rows;
pub mod bend_table;
mod bill_look;
pub mod change_list;
mod click_refusal;
pub mod cut_rows;
pub mod dim_arrange;
pub mod dim_interrupt;
mod dim_lines;
pub mod dim_reroute;
pub mod dim_rows;
pub mod drawing;
pub mod drawing_annots;
pub mod drawing_bills;
pub mod drawing_check;
pub mod drawing_dims;
pub mod drawing_edit;
pub mod drawing_generate;
pub mod drawing_insert;
pub mod drawing_marks;
pub mod drawing_style;
pub mod drawing_views;
pub mod edge_line;
pub mod export_pdf;
pub mod frame_rows;
pub mod hole_note;
pub mod hole_ring;
mod line_rows;
pub mod note_copies;
pub(crate) mod part_notes;
pub mod point_table;
pub mod region_rows;
pub mod sheet_notes;
pub mod sheet_order;
pub mod sheet_template;
pub mod surface_rows;
pub mod table_file;
mod view_arrange;
pub mod view_breaks;
pub mod view_limit;
pub mod view_part_rows;
pub mod view_place;
pub mod view_rows;
mod view_set;
pub mod view_to_sheet;
mod word_rows;

#[allow(unused_imports)] // The shared commands, reached as `crate::commands::...`.
pub use kangal_cmd_base::commands::*;
