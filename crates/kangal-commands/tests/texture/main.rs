// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of Generative Texture and the block editor: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test texture` runs them.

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

mod artisan_body_blocks_tests;
mod artisan_command_results_tests;
mod artisan_deform_blocks_tests;
#[path = "session_artisan_edges_and_joins_tests.rs"]
mod artisan_edges_and_joins_tests;
mod artisan_evaluate_blocks_tests;
mod artisan_field_blocks_tests;
#[path = "session_artisan_geometry_tests.rs"]
mod artisan_geometry_tests;
#[path = "session_artisan_joined_tests.rs"]
mod artisan_joined_tests;
#[path = "session_artisan_picks_and_lofts_tests.rs"]
mod artisan_picks_and_lofts_tests;
mod artisan_piece_blocks_tests;
#[path = "session_artisan_tests.rs"]
mod artisan_tests;
#[path = "session_artisan_workbench_tests.rs"]
mod artisan_workbench_tests;
mod block_library_tests;
#[path = "session_fill_placement_tests.rs"]
mod fill_placement_tests;
#[path = "session_free_mesh_tests.rs"]
mod free_mesh_tests;
#[path = "session_from_mesh_tests.rs"]
mod from_mesh_tests;
#[path = "session_gen_texture_tests.rs"]
mod gen_texture_tests;
#[path = "session_graded_fill_tests.rs"]
mod graded_fill_tests;
#[path = "session_infill_tests.rs"]
mod infill_tests;
mod kept_texture_tests;
#[path = "session_lattice_3mf_tests.rs"]
mod lattice_3mf_tests;
mod part_list_tests;
#[path = "session_ruled_fill_tests.rs"]
mod ruled_fill;
#[path = "session_scan_grid_tests.rs"]
mod scan_grid_tests;
#[path = "session_surface_texture_tests.rs"]
mod surface_texture_tests;
#[path = "session_texture_features_tests.rs"]
mod texture_features_tests;
#[path = "session_texture_limits_tests.rs"]
mod texture_limits_tests;
#[path = "session_texture_solid_tests.rs"]
mod texture_solid_tests;
#[path = "session_voxel_grid_tests.rs"]
mod voxel_grid_tests;
// new-tool: session tests
