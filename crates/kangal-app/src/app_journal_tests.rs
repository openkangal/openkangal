// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the command journal: the Tools menu saves the journal and runs
//! a macro, and the status bar says how the macro went.

use super::site_tests::shown;
use super::tests::{harness_with, press};
use crate::files::MemoryFiles;
use egui_kittest::kittest::Queryable as _;
use kangal_core::journal::Journal;
use kangal_core::session::Session;

/// A journal of a sketch on the xy plane with a rectangle.
fn recorded() -> String {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(kangal_core::DVec2::new(0.0, 0.0), 0.0);
    s.point(kangal_core::DVec2::new(30.0, 10.0), 0.0);
    s.journal().text()
}

#[test]
fn the_tools_menu_saves_the_journal_and_runs_a_macro_and_the_status_bar_says_how_it_went() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    // Both entries are in the Tools menu.
    press(&mut h, "Tools");
    h.get_by_label("Save Journal...");
    h.get_by_label("Run Macro...");

    // Run Macro...: the chosen file is replayed.
    *files.macro_text.borrow_mut() = Some(recorded());
    press(&mut h, "Run Macro...");
    h.run_steps(5);
    let session = &h.state().session;
    let sketch = session
        .cx
        .active_sketch
        .expect("the macro entered the sketch");
    assert_eq!(session.cx.doc.sketch(sketch).unwrap().elements.len(), 4);
    assert_eq!(
        session.macro_message(),
        Some(("Macro done: 6 steps".to_owned(), true))
    );
    // The panel of messages may say it too.
    assert!(shown(&h, "Macro done: 6 steps"));

    // Save Journal...: the journal of the session, as a file.
    press(&mut h, "Tools");
    press(&mut h, "Save Journal...");
    h.run_steps(3);
    let (name, bytes) = files.exported.borrow().clone().expect("a file was stored");
    assert!(name.ends_with(".kjournal"), "{name}");
    let saved = Journal::parse(&String::from_utf8(bytes).unwrap()).unwrap();
    assert_eq!(saved, h.state().session.journal());

    // A macro that fails says where and why, in the status bar.
    let broken = recorded().replacen(
        "{\"step\":\"point\"",
        "{\"step\":\"click_element\",\"sketch\":1,\"element\":42}\n{\"step\":\"point\"",
        1,
    );
    *files.macro_text.borrow_mut() = Some(broken);
    press(&mut h, "Tools");
    press(&mut h, "Run Macro...");
    h.run_steps(5);
    let (text, ok) = h.state().session.macro_message().unwrap();
    assert!(!ok);
    assert!(text.starts_with("Macro stopped at step"), "{text}");
    assert!(shown(&h, "Macro stopped at step"));
}
