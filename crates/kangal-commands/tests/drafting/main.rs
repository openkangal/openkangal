// SPDX-License-Identifier: AGPL-3.0-or-later
//! Behaviour tests of drawings: each file drives one
//! area the way a user does (events in, state out), with every built-in
//! command installed. `cargo test -p kangal-commands --test drafting` runs them.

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

#[path = "session_drawing_bill_tests.rs"]
mod drawing_bill_tests;
#[path = "session_drawing_compare_tests.rs"]
mod drawing_compare_tests;
#[path = "session_drawing_editing_tests.rs"]
mod drawing_editing_tests;
#[path = "session_drawing_fits_tests.rs"]
mod drawing_fits_tests;
#[path = "session_drawing_gen_parts_tests.rs"]
mod drawing_gen_parts_tests;
#[path = "session_drawing_gen_rows_tests.rs"]
mod drawing_gen_rows_tests;
#[path = "session_drawing_gen_shaft_tests.rs"]
mod drawing_gen_shaft_tests;
#[path = "session_drawing_gen_tests.rs"]
mod drawing_gen_tests;
#[path = "session_drawing_links_tests.rs"]
mod drawing_links_tests;
#[path = "session_drawing_marks_tests.rs"]
mod drawing_marks_tests;
#[path = "session_drawing_options_tests.rs"]
mod drawing_options_tests;
#[path = "session_drawing_paper_tests.rs"]
mod drawing_paper_tests;
#[path = "session_drawing_parts_tests.rs"]
mod drawing_parts_tests;
#[path = "session_drawing_pdf_tests.rs"]
mod drawing_pdf_tests;
#[path = "session_drawing_pointer_tests.rs"]
mod drawing_pointer_tests;
#[path = "session_drawing_refusals_tests.rs"]
mod drawing_refusals_tests;
#[path = "session_drawing_room_tests.rs"]
mod drawing_room_tests;
#[path = "session_drawing_sheets_tests.rs"]
mod drawing_sheets_tests;
#[path = "session_drawing_shop_tests.rs"]
mod drawing_shop_tests;
#[path = "session_drawing_slanted_tests.rs"]
mod drawing_slanted_tests;
#[path = "session_drawing_tests.rs"]
mod drawing_tests;
#[path = "session_drawing_tidy_tests.rs"]
mod drawing_tidy_tests;
#[path = "session_drawing_unfolded_tests.rs"]
mod drawing_unfolded_tests;
#[path = "session_drawing_views_tests.rs"]
mod drawing_views_tests;
#[path = "session_drawing_whole_tests.rs"]
mod drawing_whole_tests;
#[path = "session_drawings_out_tests.rs"]
mod drawings_out_tests;
mod drawn_parts;
#[path = "session_part_notes_drawn_tests.rs"]
mod part_notes_drawn_tests;
#[allow(dead_code)]
#[path = "../support/parts.rs"]
mod parts;
// new-tool: session tests
