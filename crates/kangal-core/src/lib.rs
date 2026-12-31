// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal core.
//!
//! Everything a front end needs lives behind [`session::Session`]: the GUI (or a
//! remote agent, or a test) only reports *events* (command started, object
//! picked, point indicated, OK pressed) and reads back *state* (prompt, dialog
//! fields, tree, meshes). No front end may implement modelling behaviour itself.

pub mod acting;
mod analysis_adopt;
pub mod analysis_axes;
pub mod analysis_axis;
pub mod analysis_bends;
pub mod analysis_bodies;
pub mod analysis_bolts;
pub mod analysis_brought;
pub mod analysis_detail;
#[doc(hidden)]
pub mod analysis_fill;
pub mod analysis_frames;
pub mod analysis_item_words;
pub mod analysis_layups;
pub mod analysis_made_of;
pub mod analysis_mechanism;
pub mod analysis_picks;
pub mod analysis_placed;
pub mod analysis_reference;
#[doc(hidden)]
pub mod analysis_sensors;
#[doc(hidden)]
pub mod analysis_session;
#[doc(hidden)]
pub mod analysis_symbols;
mod analysis_tree;
mod analysis_tree_structure;
pub mod artisan_block_file;
pub mod artisan_examples;
pub mod artisan_preview;
pub mod artisan_report;
pub mod artisan_workbench;
#[doc(hidden)]
pub mod asm_journal;
mod asm_update;
pub mod block_library;
pub mod chain_bridge;
pub mod command;
pub mod command_list;
pub mod compare_bridge;
pub mod computed_shown;
pub mod customize;
pub mod diag;
pub mod diagram;
mod follow_rows;
pub mod study_map;
mod study_tree;
pub use analysis_tree::{AnalysisRow, RowMark};
pub mod analysis_rules;
pub mod analysis_shown;
pub mod analysis_source;
mod analysis_source_bytes;
mod analysis_source_read;
mod analysis_stamp;
pub mod analysis_state;
pub mod drawing_compare;
pub mod drawing_display;
pub mod drawing_export;
pub mod drawing_paper;
pub mod drawing_pointer;
mod drawing_screen;
#[doc(hidden)]
pub mod drawing_session;
pub mod drawings_out;
pub use drawing_session::{DrawingRow, DrawingRowKind};
pub mod chain_results;
pub mod face_layers;
pub mod file_management;
pub mod file_version;
pub mod graph_source;
pub mod held;
pub mod help;
mod hole_width;
mod import_loose;
pub mod insert_menu;
pub mod interface;
pub mod intern;
pub mod journal;
mod journal_start;
mod journal_trust;
mod kinematics_rows;
pub mod linked_files;
mod looks_rows;
pub mod messages;
pub mod options;
mod outlets;
pub mod plugin_script;
mod product_cut_rows;
pub mod product_file;
pub mod product_lines;
mod product_weld_rows;
pub mod properties_target;
pub mod recovery;
pub mod recovery_question;
pub mod recovery_unreadable;
mod recovery_view;
pub mod registry;
pub mod ribbon;
pub mod ribbon_unknown;
pub mod runs;
pub mod selecting;
pub mod session;
mod session_artisan;
mod session_asm_tree;
pub mod session_catalogue;
mod session_computations;
mod session_document_macros;
mod session_drawing_tables;
mod session_file_management;
mod session_filling;
mod session_geometry;
pub mod session_graph;
mod session_group;
mod session_import;
mod session_in_context;
mod session_journal;
mod session_kept_geometry;
pub mod session_knowledge;
mod session_material;
pub mod session_move;
pub mod session_params;
mod session_park;
mod session_plugin_results;
pub mod session_preview;
pub mod session_projection;
#[doc(hidden)]
mod session_shapes;
pub mod session_shortcut_keys;
pub mod session_shortcuts;
pub mod session_slot_menu;
mod session_table_curves;
pub mod session_tree;
pub mod session_update;
pub mod sheet_order;
pub mod shortcuts;
pub mod site;
pub mod start_analysis;
pub mod start_manufacturing;
pub mod start_menu;
pub mod start_rows;
pub mod tool_search;
pub mod toolbar_custom;
pub mod toolbar_layout;
pub mod units;
pub mod vault_bridge;
pub mod view_settings;
pub mod workbench;
pub mod workspace;

#[cfg(test)]
mod artisan_blocks_tests;
#[cfg(test)]
mod byte_order_mark_tests;
#[cfg(test)]
mod samples_tests;
#[cfg(test)]
#[allow(dead_code, unused_imports)] // Each test program uses a part.
#[path = "../../kangal-model/src/test_support/mod.rs"]
mod test_support;

pub use glam::{DVec2, DVec3};
pub use kangal_model::*;
pub use session_journal::{runs_in_macro, ReplayFailure, ReplayResult};

/// The constraints of a product: `kangal_model::asm_constraint`, and Update,
/// which moves the components of a session's product.
pub mod asm_constraint {
    pub use crate::asm_update::{refresh, update};
    pub use kangal_model::asm_constraint::*;
}
