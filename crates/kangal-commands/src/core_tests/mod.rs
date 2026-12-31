// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of modules of `kangal-core` that need a command, the ribbon, the help
//! or a text: those are registered here, so the tests are here too.

mod analysis_made_of_tests;
mod artisan_tests;
mod body_tests;
mod build_tests;
mod catalogue_need_tests;
mod customize_tests;
mod diag_tests;
mod drawing_export_tests;
mod drawing_paper_tests;
mod expr_tests;
mod hand_over_tests;
mod i18n_tests;
mod interface_tests;
mod lens_table_tests;
mod params_tests;
mod product_lines_tests;
mod recovery_question_tests;
mod recovery_tests;
mod registry_tests;
mod ribbon_tests;
mod runs_tests;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod samples_tests;
mod session_shortcuts_tests;
mod shortcuts_tests;
mod sketch_tree_tests;
mod start_menu_tests;
mod start_rows_tests;
#[cfg(feature = "analysis")]
mod study_form_words_tests;
#[cfg(not(target_arch = "wasm32"))]
#[path = "../../tests/common/summary.rs"]
mod summary;
#[cfg(all(feature = "all", not(target_arch = "wasm32")))]
mod text_keys_tests;
mod tool_search_tests;
mod toolbar_layout_tests;
mod workbench_tests;
mod workplaces_tests;
mod workspace_tests;
