// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of Part Design: sketched features, dress-ups, patterns, bodies and names: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test part` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../common/mod.rs"]
mod common;
#[path = "../support/parts.rs"]
mod parts;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

#[path = "session_affinity_and_multi_pad_tests.rs"]
mod affinity_and_multi_pad_tests;
#[path = "session_axis_system_and_scaling_tests.rs"]
mod axis_system_and_scaling_tests;
#[path = "session_bar_frame_tests.rs"]
mod bar_frame_tests;
#[path = "session_bodies_tests.rs"]
mod bodies_tests;
#[path = "session_body_options_tests.rs"]
mod body_options_tests;
#[path = "session_cable_bundle_tests.rs"]
mod cable_bundle_tests;
#[path = "session_chamfer_tests.rs"]
mod chamfer_tests;
#[path = "session_cutting_tests.rs"]
mod cutting_tests;
#[path = "session_draft_angle_tests.rs"]
mod draft_angle_tests;
#[path = "session_draft_kinds_tests.rs"]
mod draft_kinds_tests;
#[path = "session_explode_tests.rs"]
mod explode_tests;
#[path = "session_extrude_ends_tests.rs"]
mod extrude_ends_tests;
#[path = "session_feature_rules_tests.rs"]
mod feature_rules_tests;
#[path = "session_feature_tests.rs"]
mod feature_tests;
#[path = "session_fillet_radii_tests.rs"]
mod fillet_radii_tests;
#[path = "session_found_features_tests.rs"]
mod found_features_tests;
#[path = "session_grip_tests.rs"]
mod grip_tests;
#[path = "session_hole_bottom_tests.rs"]
mod hole_bottom_tests;
#[path = "session_hole_extras_tests.rs"]
mod hole_extras_tests;
#[path = "session_hole_options_tests.rs"]
mod hole_options_tests;
#[path = "session_hole_pattern_tests.rs"]
mod hole_pattern_tests;
#[path = "session_hole_tests.rs"]
mod hole_tests;
#[path = "session_hole_thread_tests.rs"]
mod hole_thread_tests;
#[path = "session_measured_points_tests.rs"]
mod measured_points_tests;
#[path = "session_middle_sizes_tests.rs"]
mod middle_sizes_tests;
#[path = "session_mould_halves_tests.rs"]
mod mould_halves_tests;
#[path = "session_mould_holes_tests.rs"]
mod mould_holes_tests;
#[path = "session_move_face_tests.rs"]
mod move_face_tests;
#[path = "session_ms_saddle_tests.rs"]
mod ms_saddle_tests;
#[path = "session_multi_sections_tests.rs"]
mod multi_sections_tests;
#[path = "session_naming_after_edits_tests.rs"]
mod naming_after_edits_tests;
#[path = "session_naming_tests.rs"]
mod naming_tests;
#[path = "session_no_effect_tests.rs"]
mod no_effect_tests;
#[path = "session_other_body_tests.rs"]
mod other_body_tests;
#[path = "session_pad_options_tests.rs"]
mod pad_options_tests;
#[path = "session_part_notes_tests.rs"]
mod part_notes_tests;
#[path = "session_pattern_copies_tests.rs"]
mod pattern_copies_tests;
#[path = "session_pattern_curve_tests.rs"]
mod pattern_curve_tests;
#[path = "session_pattern_objects_tests.rs"]
mod pattern_objects_tests;
#[path = "session_pattern_options_tests.rs"]
mod pattern_options_tests;
#[path = "session_patterns_tests.rs"]
mod patterns_tests;
#[path = "session_pipes_tests.rs"]
mod pipes_tests;
#[path = "session_reference_more_tests.rs"]
mod reference_more_tests;
#[path = "session_reference_tests.rs"]
mod reference_tests;
#[path = "session_regroup_tests.rs"]
mod regroup_tests;
#[path = "session_remove_face_tests.rs"]
mod remove_face_tests;
#[path = "session_remove_lump_tests.rs"]
mod remove_lump_tests;
#[path = "session_replace_face_tests.rs"]
mod replace_face_tests;
#[path = "session_revolve_open_tests.rs"]
mod revolve_open_tests;
#[path = "session_revolve_tests.rs"]
mod revolve_tests;
#[path = "session_rib_tests.rs"]
mod rib_tests;
#[path = "session_antenna_layout_tests.rs"]
mod session_antenna_layout_tests;
#[path = "session_bladed_wheel_tests.rs"]
mod session_bladed_wheel_tests;
#[path = "session_core_layout_tests.rs"]
mod session_core_layout_tests;
#[path = "session_lens_tests.rs"]
mod session_lens_tests;
#[path = "session_machine_layout_tests.rs"]
mod session_machine_layout_tests;
#[path = "session_stages_tests.rs"]
mod session_stages_tests;
#[path = "session_standard_part_tests.rs"]
mod session_standard_part_tests;
#[path = "session_volute_tests.rs"]
mod session_volute_tests;
#[path = "session_shaft_limits_tests.rs"]
mod shaft_limits_tests;
#[path = "session_shell_tests.rs"]
mod shell_tests;
#[path = "session_slot_menu_tests.rs"]
mod slot_menu_tests;
#[path = "session_slot_tests.rs"]
mod slot_tests;
#[path = "session_small_detail_tests.rs"]
mod small_detail_tests;
#[path = "session_solid_combine_tests.rs"]
mod solid_combine_tests;
#[path = "session_split_pieces_tests.rs"]
mod split_pieces_tests;
#[path = "session_stepped_limit_tests.rs"]
mod stepped_limit_tests;
#[path = "session_stiffener_tests.rs"]
mod stiffener_tests;
#[path = "session_thickness_tests.rs"]
mod thickness_tests;
#[path = "session_thread_tap_tests.rs"]
mod thread_tap_tests;
#[path = "session_transform_tests.rs"]
mod transform_tests;
#[path = "session_tube_tests.rs"]
mod tube_tests;
#[path = "session_union_trim_tests.rs"]
mod union_trim_tests;
#[path = "session_up_to_surface_tests.rs"]
mod up_to_surface_tests;
#[path = "session_user_pattern_and_crown_tests.rs"]
mod user_pattern_and_crown_tests;
#[path = "session_weld_edge_tests.rs"]
mod weld_edge_tests;
#[path = "session_zoom_area_and_hidden_space_tests.rs"]
mod zoom_area_and_hidden_space_tests;
// new-tool: session tests
#[path = "session_words_to_come_tests.rs"]
mod words_to_come_tests;
