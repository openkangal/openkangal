// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of what every workbench has: files, tree, parameters, measuring, options, and the session itself: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test general` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../support/parts.rs"]
mod parts;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

#[path = "session_all_checks_tests.rs"]
mod all_checks_tests;
mod base;
#[path = "session_chain_turn_tests.rs"]
mod chain_turn_tests;
#[path = "session_changed_file_tests.rs"]
mod changed_file_tests;
#[path = "session_compare_tests.rs"]
mod compare_tests;
mod damaged_files_tests;
mod decimal_sign_tests;
#[path = "session_design_table_tests.rs"]
mod design_table_tests;
mod document_units_tests;
#[path = "session_export_and_measure_tests.rs"]
mod export_and_measure_tests;
#[path = "session_export_options_tests.rs"]
mod export_options_tests;
#[path = "session_export_surfaces_tests.rs"]
mod export_surfaces_tests;
#[path = "session_file_management_tests.rs"]
mod file_management_tests;
#[path = "session_find_sizes_tests.rs"]
mod find_sizes_tests;
#[path = "session_graphics_tests.rs"]
mod graphics_tests;
#[path = "session_hot_values_tests.rs"]
mod hot_values_tests;
#[path = "session_import_skins_tests.rs"]
mod import_skins_tests;
#[path = "session_import_tests.rs"]
mod import_tests;
#[path = "session_journal_tests.rs"]
mod journal_tests;
mod journal_trust_tests;
#[path = "session_keep_measure_tests.rs"]
mod keep_measure_tests;
#[path = "kept_geometry_tests.rs"]
mod kept_geometry_tests;
#[path = "session_knowledge_more_tests.rs"]
mod knowledge_more_tests;
mod macro_reach_tests;
#[path = "session_macro_tests.rs"]
mod macro_tests;
#[path = "session_material_tests.rs"]
mod material_tests;
#[path = "session_material_window_tests.rs"]
mod material_window_tests;
#[path = "session_measure_infinite_tests.rs"]
mod measure_infinite_tests;
#[path = "session_measure_options_tests.rs"]
mod measure_options_tests;
#[path = "session_measure_wall_tests.rs"]
mod measure_wall_tests;
#[path = "session_mend_picks_tests.rs"]
mod mend_picks_tests;
#[path = "session_messages_tests.rs"]
mod messages_tests;
#[path = "session_new_version_tests.rs"]
mod new_version_tests;
#[path = "session_open_path_tests.rs"]
mod open_path_tests;
#[path = "session_options_tests.rs"]
mod options_tests;
#[path = "options_window_tests.rs"]
mod options_window_tests;
#[path = "session_organise_tests.rs"]
mod organise_tests;
#[path = "session_param_limits_tests.rs"]
mod param_limits_tests;
#[path = "session_params_tests.rs"]
mod params_tests;
#[path = "session_paste_special_tests.rs"]
mod paste_special_tests;
#[path = "session_preview_tests.rs"]
mod preview_tests;
#[path = "session_properties_tests.rs"]
mod properties_tests;
#[path = "ready_macro_tests.rs"]
mod ready_macro_tests;
#[path = "session_replace_tests.rs"]
mod replace_tests;
#[path = "session_same_document_tests.rs"]
mod same_document_tests;
#[path = "session_save_all_tests.rs"]
mod save_all_tests;
#[path = "session_save_as_type_tests.rs"]
mod save_as_type_tests;
#[path = "session_selecting_tests.rs"]
mod selecting_tests;
#[path = "session_material_test_tests.rs"]
mod session_material_test_tests;
#[path = "session_vault_stage_tests.rs"]
mod session_vault_stage_tests;
mod site_account_tests;
mod site_tests;
#[path = "session_small_helps_tests.rs"]
mod small_helps_tests;
mod spoken_texts_tests;
#[path = "session_stop_tests.rs"]
mod stop_tests;
#[path = "session_stopped_preview_tests.rs"]
mod stopped_preview_tests;
#[path = "session_template_shelf_tests.rs"]
mod template_shelf_tests;
#[path = "session_template_tests.rs"]
mod template_tests;
#[path = "session_tree_tests.rs"]
mod tree_tests;
#[path = "session_update_tests.rs"]
mod update_tests;
#[path = "session_values_tests.rs"]
mod values_tests;
#[path = "session_vault_folder_tests.rs"]
mod vault_folder_tests;
#[path = "session_vault_geometry_tests.rs"]
mod vault_geometry_tests;
#[path = "session_vault_tests.rs"]
mod vault_tests;
#[path = "session_view_settings_tests.rs"]
mod view_settings_tests;
#[path = "session_view_tests.rs"]
mod view_tests;
// new-tool: session tests
