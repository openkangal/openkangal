// SPDX-License-Identifier: AGPL-3.0-or-later
//! The GUI test modules of the window (`app_*_tests.rs` beside this folder).

use super::*;

#[cfg(test)]
#[path = "../app_assembly_tests.rs"]
mod assembly_tests;

#[cfg(test)]
#[path = "../app_recovery_tests.rs"]
mod recovery_tests;

#[cfg(test)]
#[path = "../app_tool_keyboard_tests.rs"]
mod tool_keyboard_tests;

#[cfg(test)]
#[path = "../app_long_ops_tests.rs"]
mod long_ops_tests;

#[cfg(test)]
#[path = "../app_file_management_tests.rs"]
mod file_management_tests;
#[cfg(test)]
#[path = "../app_vault_tests.rs"]
mod vault_tests;
#[cfg(test)]
#[path = "../app_workspace_tests.rs"]
mod workspace_tests;

#[cfg(test)]
#[path = "../app_selecting_tests.rs"]
mod selecting_tests;

#[cfg(test)]
#[path = "../app_product_tree_tests.rs"]
mod product_tree_tests;
#[cfg(test)]
#[path = "../app_tree_ops_tests.rs"]
mod tree_ops_tests;

#[cfg(test)]
#[path = "../app_params_tests.rs"]
mod params_tests;
#[cfg(test)]
#[path = "../app_update_tests.rs"]
mod update_tests;

#[cfg(test)]
#[path = "../app_shortcut_tests.rs"]
mod shortcut_tests;

#[cfg(test)]
#[path = "../app_journal_tests.rs"]
mod journal_tests;

#[cfg(test)]
#[path = "../app_surface_sweep_tests.rs"]
mod surface_sweep_tests;

#[cfg(test)]
#[path = "../app_wireframe_tests.rs"]
pub(crate) mod wireframe_tests;

#[cfg(test)]
#[path = "../app_join_tests.rs"]
pub(crate) mod join_tests;

#[cfg(test)]
#[path = "../app_reference_tests.rs"]
mod reference_tests;

#[cfg(test)]
#[path = "../app_projection_tests.rs"]
pub(crate) mod projection_tests;

#[cfg(test)]
#[path = "../app_profile_options_tests.rs"]
mod profile_options_tests;

#[cfg(test)]
#[path = "../app_tool_settings_tests.rs"]
mod tool_settings_tests;

#[cfg(test)]
#[path = "../app_directed_tests.rs"]
mod directed_tests;

#[cfg(test)]
#[path = "../app_ribbon_pins_tests.rs"]
mod ribbon_pins_tests;

#[cfg(test)]
#[path = "../app_workbench_switcher_tests.rs"]
mod workbench_switcher_tests;

#[cfg(test)]
#[path = "../app_toolbar_tests.rs"]
mod toolbar_tests;

#[cfg(all(test, feature = "snapshots"))]
#[path = "../app_snapshots/mod.rs"]
mod snapshots;

#[cfg(test)]
#[path = "../app_remote.rs"]
mod remote_tests;

#[cfg(test)]
#[path = "../app_profile_tests.rs"]
mod profile_tests;

#[cfg(test)]
#[path = "../app_spline_tests.rs"]
mod spline_tests;

#[cfg(test)]
#[path = "../app_modify_tests.rs"]
mod modify_tests;

#[cfg(test)]
#[path = "../app_analysis_tests.rs"]
mod analysis_tests;
#[cfg(test)]
#[path = "../app_freeform_tests.rs"]
mod freeform_tests;
#[cfg(test)]
#[path = "../app_hole_tests.rs"]
mod hole_tests;

#[cfg(test)]
#[path = "../app_analysis_ribbon_tests.rs"]
mod analysis_ribbon_tests;
#[cfg(test)]
#[path = "../app_dialog_tests.rs"]
mod dialog_tests;
#[cfg(test)]
#[path = "../app_dialog_window_tests.rs"]
mod dialog_window_tests;
#[cfg(test)]
#[path = "../app_material_window_tests.rs"]
mod material_window_tests;
#[cfg(test)]
#[path = "../app_pocket_tests.rs"]
mod pocket_tests;
#[cfg(test)]
#[path = "../app_ribbon_family_tests.rs"]
mod ribbon_family_tests;
#[cfg(test)]
#[path = "../app_shaft_tests.rs"]
mod shaft_tests;
#[cfg(test)]
#[path = "../app_static_case_tests.rs"]
mod static_case_tests;
#[cfg(test)]
#[path = "../app_study_map_tests.rs"]
mod study_map_tests;
#[cfg(test)]
#[path = "../app_transform_tests.rs"]
mod transform_tests;

#[cfg(test)]
#[path = "../app_bodies_tests.rs"]
mod bodies_tests;

#[cfg(test)]
#[path = "../app_patterns_tests.rs"]
mod patterns_tests;

#[cfg(test)]
#[path = "../app_chamfer_tests.rs"]
mod chamfer_tests;

#[cfg(test)]
#[path = "../app_fillet_tests.rs"]
mod fillet_tests;

#[cfg(test)]
#[path = "../app_dialog_width_tests.rs"]
mod dialog_width_tests;
#[cfg(test)]
#[path = "../app_menu_click_tests.rs"]
mod menu_click_tests;
#[cfg(test)]
#[path = "../app_shell_tests.rs"]
mod shell_tests;

#[cfg(test)]
#[path = "../app_thickness_tests.rs"]
mod thickness_tests;

#[cfg(test)]
#[path = "../app_messages_tests.rs"]
mod messages_tests;

#[cfg(test)]
#[path = "../app_site_tests.rs"]
mod site_tests;

#[cfg(test)]
#[path = "../app_update_self_tests.rs"]
mod update_self_tests;

#[cfg(test)]
#[path = "../app_site_trial_tests.rs"]
mod site_trial_tests;

#[cfg(test)]
#[path = "../app_view_tests.rs"]
mod view_tests;

#[cfg(test)]
#[path = "../app_next_window_tests.rs"]
mod next_window_tests;

#[cfg(test)]
#[path = "../app_axis_system_and_user_pattern_tests.rs"]
mod axis_system_and_user_pattern_tests;

#[cfg(test)]
#[path = "../app_parts_by_clicks_tests.rs"]
mod parts_by_clicks_tests;

#[cfg(test)]
#[path = "../app_dialog_and_clipboard_tests.rs"]
mod dialog_and_clipboard_tests;
#[cfg(test)]
#[path = "../app_measure_tests.rs"]
mod measure_tests;
#[cfg(test)]
#[path = "../app_options_tests.rs"]
mod options_tests;
#[cfg(test)]
#[path = "../app_properties_tests.rs"]
mod properties_tests;
#[cfg(all(test, feature = "snapshots"))]
#[path = "../test_gpu.rs"]
pub(crate) mod test_gpu;
#[cfg(test)]
#[path = "../app_tool_search_tests.rs"]
mod tool_search_tests;
#[cfg(test)]
#[path = "../app_zoom_area_and_hidden_space_tests.rs"]
mod zoom_area_and_hidden_space_tests;

#[cfg(test)]
#[path = "../app_graphics_tests.rs"]
mod graphics_tests;

#[cfg(test)]
#[path = "../app_harness_parts_tests.rs"]
mod harness_parts_tests;

#[cfg(test)]
#[path = "../app_artisan_canvas_tests.rs"]
mod artisan_canvas_tests;
#[cfg(test)]
#[path = "../app_artisan_workbench_tests.rs"]
mod artisan_workbench_tests;
#[cfg(test)]
#[path = "../app_block_library_tests.rs"]
mod block_library_tests;
#[cfg(test)]
#[path = "../app_canvas_wires_tests.rs"]
mod canvas_wires_tests;
#[cfg(test)]
#[path = "../app_catalogue_tests.rs"]
mod catalogue_tests;
#[cfg(test)]
#[path = "../app_design_graph_tests.rs"]
mod design_graph_tests;
#[cfg(test)]
#[path = "../app_macro_block_tests.rs"]
mod macro_block_tests;

#[cfg(test)]
#[path = "../app_customize_tests.rs"]
mod customize_tests;
#[cfg(test)]
#[path = "../app_harness_asm_depth_tests.rs"]
mod harness_asm_depth_tests;
#[cfg(all(test, feature = "trials"))]
#[path = "../app_harness_bicycle_tests.rs"]
mod harness_bicycle_tests;
#[cfg(test)]
#[path = "../app_harness_bottle_and_stand_tests.rs"]
mod harness_bottle_and_stand_tests;
#[cfg(test)]
#[path = "../app_harness_drawings_tests.rs"]
mod harness_drawings_tests;
#[cfg(all(test, feature = "trials"))]
#[path = "../app_harness_gearbox_tests.rs"]
mod harness_gearbox_tests;
#[cfg(all(test, feature = "trials"))]
#[path = "../app_harness_hairdryer_tests.rs"]
mod harness_hairdryer_tests;
#[cfg(all(test, feature = "trials"))]
#[path = "../app_harness_lamp_tests.rs"]
mod harness_lamp_tests;
#[cfg(test)]
#[path = "../app_harness_surface_parts_tests.rs"]
mod harness_surface_parts_tests;
#[cfg(test)]
#[path = "../app_harness_texture_tests.rs"]
mod harness_texture_tests;
#[cfg(test)]
#[path = "../app_harness_vice_product_tests.rs"]
mod harness_vice_product_tests;
#[cfg(all(test, feature = "trials"))]
#[path = "../app_harness_wankel_tests.rs"]
mod harness_wankel_tests;
#[cfg(test)]
#[path = "../app_macro_tests.rs"]
mod macro_tests;
#[cfg(test)]
#[path = "../app_waiting_tests.rs"]
mod waiting_tests;
