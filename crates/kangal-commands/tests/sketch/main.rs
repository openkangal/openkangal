// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of the Sketcher: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test sketch` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "session_animate_tests.rs"]
mod animate_tests;
#[path = "../common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../support/parts.rs"]
mod parts;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

#[path = "session_analysis_tests.rs"]
mod analysis_tests;
#[path = "session_cam_tests.rs"]
mod cam_tests;
#[path = "session_clash_and_curve_tests.rs"]
mod clash_and_curve_tests;
#[path = "session_constraint_definition_tests.rs"]
mod constraint_definition_tests;
#[path = "session_corner_chain_tests.rs"]
mod corner_chain_tests;
#[path = "session_dimension_tests.rs"]
mod dimension_tests;
#[path = "session_directed_tests.rs"]
mod directed_tests;
#[path = "session_drawn_files_tests.rs"]
mod drawn_files_tests;
#[path = "session_ellipse_tests.rs"]
mod ellipse_tests;
#[path = "session_geometry_3d_tests.rs"]
mod geometry_3d_tests;
#[path = "session_modify_tests.rs"]
mod modify_tests;
#[path = "session_offset_3d_tests.rs"]
mod offset_3d_tests;
#[path = "session_points_at_tests.rs"]
mod points_at_tests;
#[path = "session_polygon_offset_tests.rs"]
mod polygon_offset_tests;
#[path = "session_profile_drag_tests.rs"]
mod profile_drag_tests;
#[path = "session_profile_tests.rs"]
mod profile_tests;
#[path = "session_projection_tests.rs"]
mod projection_tests;
#[path = "session_sketch_angles_and_tangency_tests.rs"]
mod sketch_angles_and_tangency_tests;
#[path = "session_sketch_arc_dimensions_tests.rs"]
mod sketch_arc_dimensions_tests;
#[path = "session_sketch_auto_tests.rs"]
mod sketch_auto_tests;
#[path = "session_sketch_axes_tests.rs"]
mod sketch_axes_tests;
#[path = "session_sketch_curves_tests.rs"]
mod sketch_curves_tests;
#[path = "session_sketch_edits_tests.rs"]
mod sketch_edits_tests;
#[path = "session_sketch_frame_tests.rs"]
mod sketch_frame_tests;
#[path = "session_sketch_kept_tests.rs"]
mod sketch_kept_tests;
#[path = "session_sketch_lines_and_connect_tests.rs"]
mod sketch_lines_and_connect_tests;
#[path = "session_sketch_options_tests.rs"]
mod sketch_options_tests;
#[path = "session_sketch_outputs_tests.rs"]
mod sketch_outputs_tests;
#[path = "session_sketch_rows_tests.rs"]
mod sketch_rows_tests;
#[path = "session_sketch_steps_tests.rs"]
mod sketch_steps_tests;
#[path = "session_sketch_support_tests.rs"]
mod sketch_support_tests;
#[path = "session_sketch_tools_tests.rs"]
mod sketch_tools_tests;
#[path = "session_sketch_view_tests.rs"]
mod sketch_view_tests;
#[path = "session_sketch_ways_tests.rs"]
mod sketch_ways_tests;
#[path = "session_smooth_joint_tests.rs"]
mod smooth_joint_tests;
#[path = "session_spline_tests.rs"]
mod spline_tests;
#[path = "session_surplus_tests.rs"]
mod surplus_tests;
#[path = "session_tool_settings_tests.rs"]
mod tool_settings_tests;
// new-tool: session tests
