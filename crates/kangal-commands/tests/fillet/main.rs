// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of the fillets of Part Design: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test fillet` runs them.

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

#[path = "session_between_tests.rs"]
mod between_tests;
#[path = "session_chamfer_options_tests.rs"]
mod chamfer_options_tests;
#[path = "session_face_fillet_tests.rs"]
mod face_fillet_tests;
#[path = "session_fillet_corner_tests.rs"]
mod fillet_corner_tests;
#[path = "session_fillet_general_tests.rs"]
mod fillet_general_tests;
#[path = "session_fillet_link_tests.rs"]
mod fillet_link_tests;
#[path = "session_fillet_options_tests.rs"]
mod fillet_options_tests;
#[path = "session_fillet_root_tests.rs"]
mod fillet_root_tests;
#[path = "session_fillet_setback_tests.rs"]
mod fillet_setback_tests;
#[path = "session_fillet_tests.rs"]
mod fillet_tests;
#[path = "session_left_out_tests.rs"]
mod left_out_tests;
#[path = "session_overlap_tests.rs"]
mod overlap_tests;
#[path = "session_tritangent_fillet_tests.rs"]
mod tritangent_fillet_tests;
#[path = "session_variable_fillet_tests.rs"]
mod variable_fillet_tests;
// new-tool: session tests
