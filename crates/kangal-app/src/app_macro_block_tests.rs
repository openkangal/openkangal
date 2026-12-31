// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of a Macro block driven like a user (docs/design/
//! artisan-core.md, 21): opened from the inspector, an example taken, used.

use super::artisan_canvas_tests::{add, big, graph};
use super::harness_parts_tests::H;
use super::tests::{menu, press};
use kangal_core::artisan_macro::{of_node, EXAMPLES};

#[test]
fn an_example_is_taken_into_the_block_with_one_button() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let node = add(&mut h, 300.0, 200.0, "Macro");
    let inputs = |h: &H| of_node(graph(h).graph.node(node).unwrap())[0].to_owned();
    assert_eq!(inputs(&h), EXAMPLES[0].inputs);
    press(&mut h, "Edit Macro...");
    press(&mut h, "Start From");
    press(&mut h, EXAMPLES[2].name);
    // The graph has it when the user says so.
    assert_eq!(inputs(&h), EXAMPLES[0].inputs);
    press(&mut h, "Use This Macro");
    assert_eq!(inputs(&h), EXAMPLES[2].inputs);
}
