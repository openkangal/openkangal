// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawings (docs/design/core-split.md): what a drawing document holds
//! (sheets, views, dimensions, annotations, templates), the projection and
//! look of its views, and the symbols of drafting. It knows of no document:
//! reading files and taking values from parts is `kangal-model`.

pub mod balloon_places;
pub mod bend_rows;
pub mod cell_formulas;
pub mod drafting_symbols;
pub mod drawing;
pub mod drawing_annot;
pub mod drawing_block;
pub mod drawing_bom;
pub mod drawing_check;
pub mod drawing_corner;
pub mod drawing_cut;
pub mod drawing_dim;
pub mod drawing_dim_arrange;
pub mod drawing_dim_box;
pub mod drawing_dim_gaps;
pub mod drawing_dim_look;
pub mod drawing_generate;
pub mod drawing_hole;
pub mod drawing_part_notes;
pub mod drawing_pens;
pub mod drawing_points;
pub mod drawing_shape;
pub mod drawing_source;
pub mod drawing_style;
pub mod drawing_template;
pub mod drawing_true;
pub mod drawing_view;
pub mod drawing_view_label;
pub mod drawing_view_look;
pub mod drawing_view_room;
pub mod drawing_weld;
pub mod drawing_words;
pub mod hatch_looks;
pub mod hole_ring;
pub mod sheet_compare;
pub mod sheet_copy;
pub mod sheet_lists;
pub mod sheet_pick;
pub mod surface_signs;
#[cfg(test)]
mod test_view;
pub mod text_lines;
pub mod typed_table;
pub mod view_cast;
pub mod view_move;
pub mod view_parts;
pub mod view_pictures;
pub mod view_rules;
