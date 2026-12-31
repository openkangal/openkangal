// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of sheet metal: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test sheet_metal` runs them.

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

#[path = "session_sheet_corner_tests.rs"]
mod sheet_corner_tests;
#[path = "session_sheet_dxf_tests.rs"]
mod sheet_dxf_tests;
#[path = "session_sheet_flange_tests.rs"]
mod sheet_flange_tests;
#[path = "session_sheet_holes_tests.rs"]
mod sheet_holes_tests;
#[path = "session_sheet_metal_tests.rs"]
mod sheet_metal_tests;
#[path = "session_sheet_options_tests.rs"]
mod sheet_options_tests;
#[path = "session_sheet_part_way_tests.rs"]
mod sheet_part_way_tests;
#[path = "session_sheet_rolled_tests.rs"]
mod sheet_rolled_tests;
#[path = "session_sheet_shop_floor_tests.rs"]
mod sheet_shop_floor_tests;
#[path = "session_sheet_shop_tests.rs"]
mod sheet_shop_tests;
#[path = "session_sheet_stamps_tests.rs"]
mod sheet_stamps_tests;
#[path = "session_sheet_steps_tests.rs"]
mod sheet_steps_tests;
#[path = "session_sheet_walls_tests.rs"]
mod sheet_walls_tests;
// new-tool: session tests
