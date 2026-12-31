// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material window (docs/design/materials.md, "The window"): its three
//! columns beside each other, a branch opened with the mouse, a value typed
//! into the table.

use super::tests::harness_sized;
use super::App;
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

type H = Harness<'static, App>;

const SIZE: egui::Vec2 = egui::vec2(1500.0, 1000.0);

/// Clicks the first thing in the window whose name starts with `text`.
fn click(h: &mut H, text: &str) {
    let window = h.state().dialog_rect;
    let all: Vec<_> = h.query_all_by_label_contains(text).collect();
    let named = |n: &&egui_kittest::Node<'_>| {
        let label = n.accesskit_node().label().unwrap_or_default();
        label.starts_with(text) && window.contains(n.rect().center())
    };
    let Some(node) = all.iter().find(named) else {
        panic!("{text} is not in the window, {} elsewhere", all.len());
    };
    node.click();
    drop(all);
    h.run_steps(4);
}

#[test]
fn a_material_is_duplicated_and_a_value_typed_into_the_table() {
    let mut h = harness_sized(MemoryFiles::default(), SIZE);
    assert!(h.state_mut().session.run("materials"));
    h.run_steps(4);
    // The columns fit beside each other.
    let window = h.state().dialog_rect;
    assert!(window.width() > 1000.0, "{window:?}");
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE);
    assert!(screen.contains_rect(window), "{window:?}");
    click(&mut h, "Built-in (");
    click(&mut h, "Stainless steels");
    click(&mut h, "Stainless steel 316L");
    let name = |h: &H| h.state().session.field_text("f_mat_name");
    assert_eq!(name(&h), "Stainless steel 316L");
    click(&mut h, "Duplicate");
    assert_eq!(name(&h), "Stainless steel 316L (2)");
    // The density is the first cell that holds 8000.
    let mut cells = h.query_all_by_value("8000");
    cells.next().expect("the density").click();
    drop(cells);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.event(egui::Event::Text("7980".into()));
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(3);
    let sheet = h.state().session.sheet("f_matw_sheet");
    let (row, column) = sheet.place("Density, Value").expect("a density");
    assert_eq!(sheet.rows[row].cells[column].text, "7980");
    // Enter ended the typing, not the window.
    assert_eq!(h.state().session.active_id(), Some("materials"));
    click(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
    let kept = h
        .state()
        .session
        .cx
        .library
        .find("Stainless steel 316L (2)");
    assert_eq!(kept.expect("in the library").density, 7980.0);
}
