// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of structural analysis: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test analysis` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_commands::{commands, explode, modules};
#[allow(unused_imports)]
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../common/border.rs"]
mod border;
#[path = "../common/mod.rs"]
mod common;
#[path = "../support/parts.rs"]
mod parts;
#[allow(dead_code, unused_imports)]
#[path = "../../../kangal-model/src/test_support/mod.rs"]
mod test_support;

#[path = "session_adjoint_tests.rs"]
mod adjoint_tests;
#[path = "session_alternating_tests.rs"]
mod alternating_tests;
#[path = "session_answers_tests.rs"]
mod answers_tests;
#[path = "session_any_number_tests.rs"]
mod any_number_tests;
#[path = "session_apart_tests.rs"]
mod apart_tests;
#[path = "bars.rs"]
mod bars;
#[path = "session_battery_tests.rs"]
mod battery_tests;
#[path = "session_bearing_tests.rs"]
mod bearing_tests;
#[path = "session_bladed_wheel_tests.rs"]
mod bladed_wheel_tests;
#[path = "session_blocks_tests.rs"]
mod blocks_tests;
#[path = "session_board_tests.rs"]
mod board_tests;
#[path = "session_bodies_tests.rs"]
mod bodies_tests;
#[path = "session_body_meshes_tests.rs"]
mod body_meshes_tests;
#[path = "session_bolt_tension_tests.rs"]
mod bolt_tension_tests;
#[path = "bolted_joint.rs"]
mod bolted_joint;
#[path = "session_burst_tests.rs"]
mod burst_tests;
#[path = "session_cell_constants_tests.rs"]
mod cell_constants_tests;
#[path = "session_closed_room_tests.rs"]
mod closed_room_tests;
#[path = "session_conditions_tests.rs"]
mod conditions_tests;
#[path = "session_connections_tests.rs"]
mod connections_tests;
#[path = "session_contact_check_tests.rs"]
mod contact_check_tests;
#[path = "session_containment_tests.rs"]
mod containment_tests;
#[path = "session_cooling_items_tests.rs"]
mod cooling_items_tests;
#[path = "session_coupled_tests.rs"]
mod coupled_tests;
#[path = "session_crack_case_tests.rs"]
mod crack_case_tests;
#[path = "session_crack_growth_tests.rs"]
mod crack_growth_tests;
#[path = "session_creep_life_tests.rs"]
mod creep_life_tests;
#[path = "session_cut_faces_tests.rs"]
mod cut_faces_tests;
#[path = "session_cut_forces_tests.rs"]
mod cut_forces_tests;
#[path = "session_cylinder_tests.rs"]
mod cylinder_tests;
#[path = "session_design_graph_cost_tests.rs"]
mod design_graph_cost_tests;
#[path = "session_design_graph_shown_tests.rs"]
mod design_graph_shown_tests;
#[path = "session_design_graph_tests.rs"]
mod design_graph_tests;
#[path = "session_design_graph_use_tests.rs"]
mod design_graph_use_tests;
#[path = "session_detail_tests.rs"]
mod detail_tests;
#[path = "session_dies_tests.rs"]
mod dies_tests;
#[path = "session_directions_tests.rs"]
mod directions_tests;
#[path = "session_edge_supports_tests.rs"]
mod edge_supports_tests;
#[path = "session_electric_tests.rs"]
mod electric_tests;
#[path = "session_emptied_boxes_tests.rs"]
mod emptied_boxes_tests;
#[path = "session_even_out_tests.rs"]
mod even_out_tests;
#[path = "session_failed_part_tests.rs"]
mod failed_part_tests;
#[path = "session_false_peaks_tests.rs"]
mod false_peaks_tests;
#[path = "session_fast_models_tests.rs"]
mod fast_models_tests;
#[path = "session_fasteners_tests.rs"]
mod fasteners_tests;
#[path = "session_fatigue_events_tests.rs"]
mod fatigue_events_tests;
#[path = "session_fatigue_rules_tests.rs"]
mod fatigue_rules_tests;
#[path = "session_fatigue_tests.rs"]
mod fatigue_tests;
#[path = "session_flame_tests.rs"]
mod flame_tests;
#[path = "session_flow_heat_tests.rs"]
mod flow_heat_tests;
#[path = "session_flow_search_tests.rs"]
mod flow_search_tests;
#[path = "session_flow_structure_tests.rs"]
mod flow_structure_tests;
#[path = "session_flow_tests.rs"]
mod flow_tests;
#[path = "session_flow_wheels_tests.rs"]
mod flow_wheels_tests;
#[path = "session_following_mesh_tests.rs"]
mod following_mesh_tests;
#[path = "session_forming_tests.rs"]
mod forming_tests;
#[path = "session_frame_tests.rs"]
mod frame_tests;
#[path = "session_friction_tests.rs"]
mod friction_tests;
#[path = "session_groups_tests.rs"]
mod groups_tests;
#[path = "session_hand_check_tests.rs"]
mod hand_check_tests;
#[path = "session_heat_loads_tests.rs"]
mod heat_loads_tests;
#[path = "session_heat_tests.rs"]
mod heat_tests;
#[path = "session_heat_walls_tests.rs"]
mod heat_walls_tests;
#[path = "session_hot_material_tests.rs"]
mod hot_material_tests;
#[path = "session_ice_tests.rs"]
mod ice_tests;
#[path = "session_impact_tests.rs"]
mod impact_tests;
#[path = "session_improve_tests.rs"]
mod improve_tests;
#[path = "session_joined_bars_tests.rs"]
mod joined_bars_tests;
#[path = "session_lattice_result_tests.rs"]
mod lattice_result_tests;
#[path = "session_light_tests.rs"]
mod light_tests;
#[path = "session_light_waves_tests.rs"]
mod light_waves_tests;
#[path = "session_load_scatter_tests.rs"]
mod load_scatter_tests;
#[path = "session_load_steps_tests.rs"]
mod load_steps_tests;
#[path = "session_loaded_tests.rs"]
mod loaded_tests;
#[path = "session_looking_inside_tests.rs"]
mod looking_inside_tests;
#[path = "session_machine_tests.rs"]
mod machine_tests;
#[path = "session_made_of_tests.rs"]
mod made_of_tests;
#[path = "session_magnetic_tests.rs"]
mod magnetic_tests;
#[path = "session_material_axes_tests.rs"]
mod material_axes_tests;
#[path = "session_melting_tests.rs"]
mod melting_tests;
#[path = "session_mesh_tests.rs"]
mod mesh_tests;
#[path = "session_mixture_tests.rs"]
mod mixture_tests;
#[path = "session_moulding_tests.rs"]
mod moulding_tests;
#[path = "session_moved_parts_tests.rs"]
mod moved_parts_tests;
#[path = "session_moving_field_tests.rs"]
mod moving_field_tests;
#[path = "session_network_courses_tests.rs"]
mod network_courses_tests;
#[path = "session_network_plants_tests.rs"]
mod network_plants_tests;
#[path = "session_network_tests.rs"]
mod network_tests;
#[path = "session_nonlinear_motion_tests.rs"]
mod nonlinear_motion_tests;
#[path = "session_nonlinear_tests.rs"]
mod nonlinear_tests;
#[path = "session_nothing_acts_tests.rs"]
mod nothing_acts_tests;
#[path = "session_only_looked_at_tests.rs"]
mod only_looked_at_tests;
#[path = "session_only_presses_tests.rs"]
mod only_presses_tests;
#[path = "session_parameter_study_tests.rs"]
mod parameter_study_tests;
#[path = "session_particles_tests.rs"]
mod particles_tests;
#[path = "session_passage_tests.rs"]
mod passage_tests;
#[path = "session_picks_in_search_tests.rs"]
mod picks_in_search_tests;
#[path = "session_plies_in_study_tests.rs"]
mod plies_in_study_tests;
#[path = "session_point_supports_tests.rs"]
mod point_supports_tests;
#[path = "session_printing_depth_tests.rs"]
mod printing_depth_tests;
#[path = "session_printing_tests.rs"]
mod printing_tests;
#[path = "session_pulse_tests.rs"]
mod pulse_tests;
#[path = "session_refining_tests.rs"]
mod refining_tests;
#[path = "session_regulated_heat_tests.rs"]
mod regulated_heat_tests;
#[path = "session_response_tests.rs"]
mod response_tests;
#[path = "session_results_tests.rs"]
mod results_tests;
#[path = "session_ribbon_kinds_tests.rs"]
mod ribbon_kinds_tests;
#[path = "rings.rs"]
mod rings;
#[path = "session_robust_design_tests.rs"]
mod robust_design_tests;
#[path = "session_rotor_housing_tests.rs"]
mod rotor_housing_tests;
#[path = "session_rotor_tests.rs"]
mod rotor_tests;
#[path = "session_rules_tests.rs"]
mod rules_tests;
#[path = "session_run_list_tests.rs"]
mod run_list_tests;
#[path = "session_running_gap_tests.rs"]
mod running_gap_tests;
#[path = "session_runs_tests.rs"]
mod runs_tests;
#[path = "session_floating_tests.rs"]
mod session_floating_tests;
#[path = "session_two_fluids_tests.rs"]
mod session_two_fluids_tests;
#[path = "session_shaft_line_tests.rs"]
mod shaft_line_tests;
#[path = "session_shape_tests.rs"]
mod shape_tests;
#[path = "session_slices_tests.rs"]
mod slices_tests;
#[path = "session_small_detail_tests.rs"]
mod small_detail_tests;
#[path = "session_solution_quality_tests.rs"]
mod solution_quality_tests;
#[path = "session_sound_tests.rs"]
mod sound_tests;
#[path = "session_sprays_tests.rs"]
mod sprays_tests;
#[path = "session_squeal_tests.rs"]
mod squeal_tests;
#[path = "session_stamp_tests.rs"]
mod stamp_tests;
#[path = "session_standard_bolts_tests.rs"]
mod standard_bolts_tests;
#[path = "session_standing_tests.rs"]
mod standing_tests;
#[path = "session_static_case_tests.rs"]
mod static_case_tests;
#[allow(dead_code)]
#[path = "../surface/steps.rs"]
mod steps;
#[path = "session_studies_tests.rs"]
mod studies_tests;
#[path = "session_study_chain_tests.rs"]
mod study_chain_tests;
#[path = "session_study_links_tests.rs"]
mod study_links_tests;
#[path = "session_study_map_tests.rs"]
mod study_map_tests;
#[path = "session_study_projects_tests.rs"]
mod study_projects_tests;
#[path = "session_sure_picks_tests.rs"]
mod sure_picks_tests;
#[path = "session_thin_bends_tests.rs"]
mod thin_bends_tests;
#[path = "session_thin_blow_tests.rs"]
mod thin_blow_tests;
#[path = "session_thin_part_tests.rs"]
mod thin_part_tests;
#[path = "session_thrown_tests.rs"]
mod thrown_tests;
#[path = "session_told_before_tests.rs"]
mod told_before_tests;
#[path = "session_told_first_tests.rs"]
mod told_first_tests;
#[path = "session_unbalance_tests.rs"]
mod unbalance_tests;
#[path = "session_uneven_shaft_tests.rs"]
mod uneven_shaft_tests;
#[path = "session_values_by_place_tests.rs"]
mod values_by_place_tests;
#[path = "session_vehicle_tests.rs"]
mod vehicle_tests;
#[path = "session_wall_limits_tests.rs"]
mod wall_limits_tests;
#[path = "session_waves_tests.rs"]
mod waves_tests;
#[path = "session_weld_fatigue_tests.rs"]
mod weld_fatigue_tests;
#[path = "session_what_matters_tests.rs"]
mod what_matters_tests;
#[path = "session_wheel_mesh_tests.rs"]
mod wheel_mesh_tests;
#[path = "session_wheel_response_tests.rs"]
mod wheel_response_tests;
#[path = "session_wheel_strength_tests.rs"]
mod wheel_strength_tests;
#[path = "session_worst_case_tests.rs"]
mod worst_case_tests;
#[path = "session_wound_layup_tests.rs"]
mod wound_layup_tests;
#[path = "session_wound_tests.rs"]
mod wound_tests;
// new-tool: session tests
#[path = "session_sweep_range_tests.rs"]
mod sweep_range_tests;
#[path = "session_swing_room_tests.rs"]
mod swing_room_tests;
