// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of the drawer Manufacturing: each file drives one area
//! the way a user does (events in, state out), with every built-in command
//! installed. `cargo test -p kangal-commands --test making` runs them.

#[allow(unused_imports)] // The names the tests use as `crate::...`.
use kangal_core::*;

kangal_commands::install_for_tests!();

#[path = "../support/parts.rs"]
mod parts;

#[path = "session_make_check_tests.rs"]
mod check_tests;
#[path = "session_make_cost_tests.rs"]
mod cost_tests;
#[path = "session_follow_program_tests.rs"]
mod follow_program_tests;
#[path = "session_form_program_tests.rs"]
mod form_program_tests;
#[path = "session_hole_steps_tests.rs"]
mod hole_steps_tests;
#[path = "session_joined_program_tests.rs"]
mod joined_program_tests;
#[path = "session_mould_numbers_tests.rs"]
mod mould_numbers_tests;
#[path = "session_make_nest_tests.rs"]
mod nest_tests;
#[path = "session_make_overview_tests.rs"]
mod overview_tests;
#[path = "session_plate_tests.rs"]
mod plate_tests;
#[path = "session_saw_list_tests.rs"]
mod saw_list_tests;
#[path = "session_make_sheet_tests.rs"]
mod sheet_tests;
mod steps;
#[path = "session_supports_tests.rs"]
mod supports_tests;
#[path = "session_tool_path_tests.rs"]
mod tool_path_tests;
#[path = "session_make_tube_tests.rs"]
mod tube_tests;
#[path = "session_turning_tests.rs"]
mod turning_tests;
