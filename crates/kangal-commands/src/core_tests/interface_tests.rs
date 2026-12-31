// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the interface settings, the command list, repeat, macros and the
//! tree and window commands (`kangal_core::interface`, `command_list.rs`) with
//! the built-in modules installed.

use crate::command_list::CommandFilter;
use crate::i18n::{tr, Lang};
use crate::interface::rows::{rows_of, Kind, Page, RowValue, ROWS};
use crate::interface::{Interface, TreeAction};
use crate::workbench::{tool_options, WorkbenchId};
use crate::workspace::Workspace;
use serde_json::json;

fn part() -> Workspace {
    // It starts with one part.
    Workspace::new()
}

#[test]
fn every_row_has_a_text_and_a_default_in_its_range() {
    let known = |key: &str| tr(Lang::En, key) != key;
    for row in ROWS {
        assert!(known(row.label) && known(row.group), "{}", row.key);
        assert!(known(row.page.label()), "{}", row.key);
        assert_eq!(row.read(&row.default().to_value()), Some(row.default()));
        if let Kind::Choice(words) = row.kind {
            for (word, label) in words {
                assert!(known(label), "{}: {word}", row.key);
            }
        }
        let same = ROWS.iter().filter(|r| r.key == row.key).count();
        assert_eq!(same, 1, "{}", row.key);
    }
    for page in [Page::Look, Page::Tree, Page::Documents, Page::Mouse] {
        assert!(rows_of(page).next().is_some(), "{page:?}");
    }
}

#[test]
fn only_changed_values_are_stored_and_unknown_ones_kept() {
    let mut i = Interface::default();
    assert!(i.is_default());
    assert!(i.set("scale", &json!(900)));
    assert_eq!(i.number("scale"), 200.0, "brought into its range");
    assert!(i.set("theme", &json!("light")));
    assert!(!i.set("theme", &json!("pink")));
    assert!(!i.set("theme", &json!(3)));
    assert!(!i.set("no_such_row", &json!(true)));
    let read = Interface::from_json(&i.to_json());
    assert_eq!(read.choice("theme"), "light");
    assert_eq!(read.number("scale"), 200.0);
    i.set("scale", &json!(100));
    i.reset_page(Page::Look);
    assert!(i.is_default());
    let later = r#"{"version": 1, "values": {"later_row": 4, "theme": 7}}"#;
    let read = Interface::from_json(later);
    assert!(read.is_default());
    assert!(read.to_json().contains("later_row"));
    assert!(Interface::from_json("not json").is_default());
}

#[test]
fn the_interface_follows_the_active_document() {
    let mut ws = part();
    ws.interface_mut().set("theme", &json!("light"));
    ws.run("new");
    assert_eq!(ws.interface().choice("theme"), "light");
    ws.run("close");
    assert_eq!(ws.interface().choice("theme"), "light");
    assert!(ws.take_interface_change().is_some());
    assert!(ws.take_interface_change().is_none());
}

#[test]
fn the_theme_follows_the_background_until_one_is_chosen() {
    use crate::interface::theme::Theme;
    use crate::options::Background;
    let on = |ws: &mut Workspace, background| {
        ws.sync_view();
        let mut o = ws.options().clone();
        o.background = background;
        ws.change_options(o);
    };
    let mut ws = Workspace::new();
    assert_eq!(ws.theme(), Theme::Dark);
    assert_eq!(ws.checked("theme_background"), Some(true));
    on(&mut ws, Background::Light);
    assert_eq!(ws.theme(), Theme::Light);
    assert!(ws.interface().is_default(), "nothing was chosen");
    // Another document has the same window.
    assert!(ws.run("new"));
    assert_eq!(ws.theme(), Theme::Light);
    // One chosen by hand stays.
    assert!(ws.run("theme_dark"));
    assert_eq!(ws.checked("theme_dark"), Some(true));
    assert_eq!(ws.checked("theme_background"), Some(false));
    assert_eq!(ws.theme(), Theme::Dark);
    on(&mut ws, Background::Gradient);
    on(&mut ws, Background::Light);
    assert_eq!(ws.theme(), Theme::Dark);
    let kept = Interface::from_json(&ws.interface().to_json());
    assert_eq!(kept.choice("theme"), "dark");
    assert!(ws.run("theme_background"));
    assert_eq!(ws.theme(), Theme::Light);
    // The two backgrounds of the same menu.
    assert_eq!(ws.checked("background_light"), Some(true));
    assert!(ws.run("background_dark"));
    assert_eq!(ws.options().background, Background::Gradient);
    assert_eq!(ws.theme(), Theme::Dark);
    assert!(ws.take_options_change().is_some(), "it is stored");
}

#[test]
fn the_command_list_shows_tools_without_a_button() {
    let ws = part();
    let all = ws.command_list(&CommandFilter::default());
    assert!(all.iter().any(|r| r.id == "pad" && r.button));
    assert!(all.iter().all(|r| !tool_options().contains(&r.id)));
    assert!(
        all.iter().all(|r| !r.id.starts_with("user_macro_")),
        "empty places are not listed"
    );
    let row = all.iter().find(|r| r.id == "corner").unwrap();
    assert!(!row.enabled && row.reason.is_some(), "a Sketcher tool");
    let without = ws.command_list(&CommandFilter {
        without_button: true,
        workbench: Some(WorkbenchId::PartDesign),
        ..Default::default()
    });
    assert!(without.iter().any(|r| r.id == "journal_run"));
    assert!(without.iter().all(|r| !r.button && r.id != "pad"));
    let found = ws.command_list(&CommandFilter {
        text: "part pad".into(),
        ..Default::default()
    });
    assert!(found.iter().any(|r| r.id == "pad"));
}

#[test]
fn repeat_runs_the_command_used_last() {
    let mut ws = Workspace::new();
    assert!(!ws.enabled("repeat_last"));
    ws.run("new");
    assert!(ws.run("sketch"));
    ws.cancel();
    assert!(ws.run("fit_all"));
    assert_eq!(ws.last_command(), Some("fit_all"));
    assert!(ws.run("sketch"));
    ws.cancel();
    assert!(ws.run("repeat_last"));
    assert_eq!(ws.active_id(), Some("sketch"));
    let recent: Vec<_> = ws.recent_commands().iter().map(|r| r.id).collect();
    assert_eq!(recent[..2], ["sketch", "fit_all"]);
    // The journal has the command itself, not the repeating.
    assert!(!ws.journal().text().contains("repeat_last"));
}

#[test]
fn the_tree_commands_ask_the_window() {
    let mut ws = part();
    ws.run("sketch");
    let running = ws.active_id();
    assert!(running.is_some());
    assert!(ws.run("tree_expand_second"));
    assert_eq!(ws.active_id(), running, "the running command stays");
    assert_eq!(ws.take_tree_action(), Some(TreeAction::Expand(2)));
    assert_eq!(ws.take_tree_action(), None);
    // Side by side needs two documents; chosen again it goes back.
    assert!(!ws.run("window_tile_vertical"));
    ws.run("new");
    assert!(ws.run("window_tile_vertical"));
    assert_eq!(ws.checked("window_tile_vertical"), Some(true));
    assert!(ws.run("window_tile_vertical"));
    assert_eq!(ws.interface().choice("arrange"), "single");
}

#[test]
fn duplicate_names_are_found_and_selected() {
    let mut ws = part();
    assert!(ws.duplicate_names().is_empty());
    let features = &mut ws.cx.doc.state.features;
    let (a, b) = (features[0].id, features[1].id);
    features[1].name = features[0].name.clone();
    let name = features[0].name.clone();
    assert_eq!(ws.duplicate_names(), [name]);
    assert!(ws.run("tree_check_names"));
    assert!(ws.cx.is_selected(a) && ws.cx.is_selected(b));
    assert!(ws.status_text.is_some());
}

#[test]
fn a_recorded_macro_runs_as_a_command() {
    let mut ws = part();
    assert!(!ws.enabled("user_macro_1"));
    assert!(ws.run("macro_record"));
    assert_eq!(ws.checked("macro_record"), Some(true));
    let xy = ws.cx.doc.state.features[0].id;
    let before = ws.cx.doc.state.features.len();
    ws.run("sketch");
    ws.click(xy, false);
    ws.run("exit_sketch");
    let made = ws.cx.doc.state.features.len() - before;
    assert!(made > 0);
    assert!(ws.run("macro_record"));
    assert_eq!(ws.interface().macros().len(), 1);
    assert_eq!(ws.interface().window(), Some(Page::Macros));
    assert!(ws
        .interface_mut()
        .rename_macro("user_macro_1", "New sketch"));
    assert_eq!(ws.command_name("user_macro_1"), "New sketch");
    // It is found by its name and does the steps again.
    assert!(ws
        .search_tools("new sk")
        .iter()
        .any(|h| h.id == "user_macro_1"));
    assert!(ws.run("user_macro_1"));
    assert_eq!(ws.cx.doc.state.features.len(), before + 2 * made);
    let read = Interface::from_json(&ws.interface().to_json());
    assert_eq!(read.macros(), ws.interface().macros());
    assert!(ws.interface_mut().delete_macro("user_macro_1"));
    assert!(!ws.run("user_macro_1"));
}

#[test]
fn a_recording_without_steps_keeps_nothing() {
    let mut ws = part();
    ws.run("macro_record");
    ws.run("macro_record");
    assert!(ws.interface().macros().is_empty());
    assert!(ws.status_text.is_some());
}

#[test]
fn values_read_as_their_kind() {
    let i = Interface::default();
    // The theme follows the background of the view until one is chosen.
    assert_eq!(i.value(&ROWS[0]), RowValue::Choice("background"));
    assert!(!i.flag("theme") && i.choice("scale").is_empty());
}
