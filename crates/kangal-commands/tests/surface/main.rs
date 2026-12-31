// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of surfaces and curves: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test surface` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../common/mod.rs"]
mod common;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

mod steps;

#[path = "session_analysis_values_tests.rs"]
mod analysis_values_tests;
#[path = "session_blend_trim_tests.rs"]
mod blend_trim_tests;
#[path = "session_bulge_tests.rs"]
mod bulge_tests;
#[path = "session_cage_tests.rs"]
mod cage_tests;
#[path = "session_closing_tests.rs"]
mod closing_tests;
#[path = "session_control_points_tests.rs"]
mod control_points_tests;
#[path = "session_curve_law_tests.rs"]
mod curve_law_tests;
#[path = "session_curve_options_tests.rs"]
mod curve_options_tests;
#[path = "session_curve_smooth_tests.rs"]
mod curve_smooth_tests;
#[path = "session_curved_ends_tests.rs"]
mod curved_ends_tests;
#[path = "session_cut_pieces_tests.rs"]
mod cut_pieces_tests;
#[path = "session_develop_tests.rs"]
mod develop_tests;
#[path = "session_ducts_tests.rs"]
mod ducts_tests;
#[path = "session_fill_points_tests.rs"]
mod fill_points_tests;
#[path = "session_flow_tests.rs"]
mod flow_tests;
#[path = "session_form_finding_tests.rs"]
mod form_finding_tests;
#[path = "session_free_edit_tests.rs"]
mod free_edit_tests;
#[path = "session_freeform_depth_tests.rs"]
mod freeform_depth_tests;
#[path = "session_freeform_tests.rs"]
mod freeform_tests;
#[path = "session_geometry_tests.rs"]
mod geometry_tests;
#[path = "session_gsd_curve_tests.rs"]
mod gsd_curve_tests;
#[path = "session_gsd_depth_tests.rs"]
mod gsd_depth_tests;
#[path = "session_gsd_options_tests.rs"]
mod gsd_options_tests;
#[path = "session_gsd_primitive_tests.rs"]
mod gsd_primitive_tests;
#[path = "session_gsd_surface_tests.rs"]
mod gsd_surface_tests;
#[path = "session_gsd_wire_tests.rs"]
mod gsd_wire_tests;
#[path = "session_height_lines_tests.rs"]
mod height_lines_tests;
#[path = "session_join_tests.rs"]
mod join_tests;
#[path = "session_laminate_tests.rs"]
mod laminate_tests;
#[path = "session_laps_tests.rs"]
mod laps_tests;
#[path = "session_layup_depth_tests.rs"]
mod layup_depth_tests;
#[path = "session_layup_tests.rs"]
mod layup_tests;
#[path = "session_look_tests.rs"]
mod look_tests;
#[path = "session_match_two_tests.rs"]
mod match_two_tests;
#[path = "session_mirrored_layup_tests.rs"]
mod mirrored_layup_tests;
#[path = "session_parallel_tests.rs"]
mod parallel_tests;
#[path = "session_parts_of_results_tests.rs"]
mod parts_of_results_tests;
#[path = "session_path_options_tests.rs"]
mod path_options_tests;
#[path = "session_pattern_places_tests.rs"]
mod pattern_places_tests;
#[path = "session_ply_groups_tests.rs"]
mod ply_groups_tests;
#[path = "session_ply_table_tests.rs"]
mod ply_table_tests;
#[path = "session_match_sides_tests.rs"]
mod session_match_sides_tests;
#[path = "session_shape_fillet_tests.rs"]
mod shape_fillet_tests;
#[path = "session_shaping_tests.rs"]
mod shaping_tests;
#[path = "session_short_cutter_tests.rs"]
mod short_cutter_tests;
#[path = "session_skin_check_tests.rs"]
mod skin_check_tests;
#[path = "session_skin_fillet_tests.rs"]
mod skin_fillet_tests;
#[path = "session_solid_plies_tests.rs"]
mod solid_plies_tests;
#[path = "session_space_curve_tests.rs"]
mod space_curve_tests;
#[path = "session_spacing_tests.rs"]
mod spacing_tests;
#[path = "session_spline_tests.rs"]
mod spline_tests;
#[path = "session_surface_ops_tests.rs"]
mod surface_ops_tests;
#[path = "session_surface_sweep_tests.rs"]
mod surface_sweep_tests;
#[path = "session_sweep_corners_tests.rs"]
mod sweep_corners_tests;
#[path = "session_sweep_hold_tests.rs"]
mod sweep_hold_tests;
#[path = "session_symmetry_tests.rs"]
mod symmetry_tests;
#[path = "session_table_curve_tests.rs"]
mod table_curve_tests;
#[path = "session_touching_circle_tests.rs"]
mod touching_circle_tests;
#[path = "session_trim_several_tests.rs"]
mod trim_several_tests;
#[path = "session_up_to_tests.rs"]
mod up_to_tests;
#[path = "session_wireframe_tests.rs"]
mod wireframe_tests;
// new-tool: session tests
