// SPDX-License-Identifier: AGPL-3.0-or-later
//! A module that is not built in reaches every consumer of the registry: the
//! ribbon, the tool search, the help and TOOLS.md, shortcuts and the session.
//! Its own test binary, so the extra module never leaks into the other tests.

#[path = "support/dummy_module.rs"]
mod dummy;

use kangal_core::i18n::{tr, Lang};
use kangal_core::registry::{install, registry};
use kangal_core::session::Session;
use kangal_core::workbench::{command_info, workbench, WorkbenchId};

kangal_commands::install_for_tests!();

fn setup() {
    // Every test of this binary installs the same module; the first wins.
    install(&[dummy::MODULE]);
    assert!(registry().modules().contains(&"dummy"));
    assert!(
        registry().problems().is_empty(),
        "{:?}",
        registry().problems()
    );
}

#[test]
fn a_module_shows_up_everywhere_without_a_central_table() {
    setup();
    // The command and its strings, in both languages.
    let info = command_info(dummy::ID).expect("registered");
    assert_eq!(info.module, "dummy");
    assert_eq!(tr(Lang::En, dummy::ID), "Dummy Tool");
    assert_eq!(tr(Lang::Tr, "tb_dummy"), "DENEME");
    // The ribbon: its group is the last of Part Design.
    let groups = workbench(WorkbenchId::PartDesign).groups();
    let last = groups.last().unwrap();
    assert_eq!(last.name, "tb_dummy");
    assert_eq!(last.commands, [dummy::ID]);
    let s = Session::new();
    assert!(s
        .ribbon_entries()
        .iter()
        .any(|e| e.group == "tb_dummy" && e.shown));
    assert!(
        s.ribbon.is_pinned(last, dummy::ID),
        "a group's first items are large"
    );
    // The tool search finds it by name, where it lives.
    let hit = s
        .search_tools("dummy")
        .into_iter()
        .find(|h| h.id == dummy::ID)
        .expect("found by the search");
    assert!(hit.location.contains("DUMMY"), "{}", hit.location);
    assert!(hit.enabled);
    // The help, its section and the generated reference.
    assert!(kangal_core::help::entry(dummy::ID).is_some());
    assert!(kangal_core::help::sections()
        .iter()
        .any(|sec| sec.title.contains(&"tb_dummy") && sec.ids == [dummy::ID]));
    assert!(kangal_core::help::markdown().contains("### Dummy Tool (`dummy_tool`)"));
    // Its default shortcut.
    assert_eq!(s.shortcut_label(dummy::ID).as_deref(), Some("Ctrl+Shift+D"));
}

#[test]
fn the_session_runs_the_module_s_command() {
    setup();
    let mut s = Session::new();
    assert!(s.run(dummy::ID));
    assert_eq!(s.active_id(), Some(dummy::ID));
    assert_eq!(s.prompt(), "Press OK to finish the dummy tool");
    s.ok();
    assert_eq!(s.active_id(), None);
}
