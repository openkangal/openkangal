// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of products: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test assembly` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../common/border.rs"]
mod border;
#[path = "../common/mod.rs"]
mod common;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

#[path = "session_absent_tests.rs"]
mod absent_tests;
#[path = "session_all_checks_tests.rs"]
mod all_checks_tests;
#[path = "session_asm_flexible_tests.rs"]
mod asm_flexible_tests;
#[path = "session_asm_journal_tests.rs"]
mod asm_journal_tests;
#[path = "session_asm_options_tests.rs"]
mod asm_options_tests;
#[path = "session_asm_symmetry_tests.rs"]
mod asm_symmetry_tests;
#[path = "session_asm_tools_tests.rs"]
mod asm_tools_tests;
#[path = "session_asm_tree_tests.rs"]
mod asm_tree_tests;
#[path = "session_asm_values_and_numbering_tests.rs"]
mod asm_values_and_numbering_tests;
#[path = "session_assembly_tests.rs"]
mod assembly_tests;
#[path = "session_bending_part_tests.rs"]
mod bending_part_tests;
#[path = "session_clash_tests.rs"]
mod clash_tests;
#[path = "session_component_state_tests.rs"]
mod component_state_tests;
#[path = "session_constraint_tests.rs"]
mod constraint_tests;
#[path = "session_doubled_tests.rs"]
mod doubled_tests;
#[path = "session_drill_tests.rs"]
mod drill_tests;
#[path = "session_equal_gaps_tests.rs"]
mod equal_gaps_tests;
#[path = "session_explode_tests.rs"]
mod explode_tests;
#[path = "session_in_context_tests.rs"]
mod in_context_tests;
#[path = "session_joints_tests.rs"]
mod joints_tests;
#[path = "session_kinematics_tests.rs"]
mod kinematics_tests;
#[path = "session_links_tests.rs"]
mod links_tests;
#[path = "session_loading_tests.rs"]
mod loading_tests;
#[path = "session_looks_tests.rs"]
mod looks_tests;
#[path = "session_mechanism_case_tests.rs"]
mod mechanism_case_tests;
#[path = "session_motion_graph_tests.rs"]
mod motion_graph_tests;
#[path = "session_motion_laws_tests.rs"]
mod motion_laws_tests;
#[path = "session_motion_range_tests.rs"]
mod motion_range_tests;
#[path = "session_move_tests.rs"]
mod move_tests;
#[path = "session_not_loaded_tests.rs"]
mod not_loaded_tests;
#[path = "session_on_curve_tests.rs"]
mod on_curve_tests;
#[path = "session_open_item_tests.rs"]
mod open_item_tests;
#[path = "session_part_number_tests.rs"]
mod part_number_tests;
#[path = "session_product_features_tests.rs"]
mod product_features_tests;
#[path = "session_put_away_tests.rs"]
mod put_away_tests;
#[path = "session_quick_joining_tests.rs"]
mod quick_joining_tests;
#[path = "session_scene_tests.rs"]
mod scene_tests;
#[path = "session_selected_first_tests.rs"]
mod selected_first_tests;
#[path = "session_sheet_order_tests.rs"]
mod sheet_order_tests;
#[path = "session_standard_gaps_tests.rs"]
mod standard_gaps_tests;
#[path = "session_standard_parts_tests.rs"]
mod standard_parts_tests;
#[path = "session_tolerance_chain_tests.rs"]
mod tolerance_chain_tests;
#[path = "session_versions_tests.rs"]
mod versions_tests;
#[path = "session_way_out_tests.rs"]
mod way_out_tests;
#[path = "session_weld_tests.rs"]
mod weld_tests;
// new-tool: session tests
