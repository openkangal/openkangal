// SPDX-License-Identifier: AGPL-3.0-or-later
//! The macro window as a user sees it (docs/design/macros.md): a recorded
//! macro is shown as text, asks for a value and runs.

use super::tests::*;
use egui_kittest::kittest::Queryable as _;

const TEXT: &str = "// openkangal macro 1
let d = ask(\"Diameter\", 8);
run(\"sketch\");
click(feature(\"xy plane\"));
run(\"circle\");
point(0, 0);
point(d / 2, 0);
run(\"exit_sketch\");
";

#[test]
fn a_macro_asks_in_its_window_and_runs() {
    let mut h = harness();
    let interface = h.state_mut().session.interface_mut();
    let id = interface.add_macro("Round", TEXT).expect("a free place");
    interface.open_macro_window(Some(id));
    h.run_steps(5);
    h.get_by_label("No mistakes");
    let before = h.state().session.cx.doc.state.features.len();
    press(&mut h, "Run");
    h.get_by_label("Values for this run");
    assert_eq!(h.state().session.cx.doc.state.features.len(), before);
    // The window lies over the menu bar, whose first menu is named so too.
    let start = h.get_all_by_label("Start").last();
    start.expect("the button of the window").click();
    h.run_steps(20);
    h.get_by_label("Done");
    let session = &h.state().session;
    assert_eq!(session.cx.doc.state.features.len(), before + 1);
    assert_eq!(session.cx.doc.undo_steps(), 1);
}

#[test]
fn a_mistake_is_said_with_its_line() {
    let mut h = harness();
    let interface = h.state_mut().session.interface_mut();
    let id = interface.add_macro("Round", TEXT).expect("a free place");
    interface.set_macro_text(id, "// openkangal macro 1\nrnu(\"sketch\");\n");
    interface.open_macro_window(Some(id));
    h.run_steps(5);
    h.get_by_label_contains("line 2: there is no function rnu; did you mean run?");
}

#[test]
fn a_macro_of_a_part_asks_before_its_first_run() {
    let mut h = harness();
    let session = &mut h.state_mut().session;
    session.keep_macro("Hello", Some(TEXT)).expect("kept");
    session.interface_mut().open_macro_window(None);
    h.run_steps(5);
    press(&mut h, "Hello");
    press(&mut h, "Run");
    h.get_by_label_contains("This macro came with the part");
    assert!(h.query_by_label("Values for this run").is_none());
    press(&mut h, "I Have Read It, Run It");
    h.get_by_label("Values for this run");
}
