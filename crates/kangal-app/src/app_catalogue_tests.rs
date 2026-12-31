// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of a catalogue driven like a user (docs/design/market-items.md):
//! opened from the inspector, a table pasted into it, a value typed, an item
//! added.

use super::artisan_canvas_tests::{add, big, graph};
use super::harness_parts_tests::{key, type_keys, H};
use super::tests::{menu, press};
use eframe::egui::{Event, Key};
use egui_kittest::kittest::Queryable as _;
use kangal_core::artisan::engine::NodeId;
use kangal_core::item::{of_node, Catalogue};
use std::sync::Arc;

fn catalogue(h: &H, node: NodeId) -> Arc<Catalogue> {
    of_node(graph(h).graph.node(node).unwrap()).unwrap()
}

#[test]
fn a_catalogue_is_pasted_and_typed_in_its_table() {
    let mut h = big();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let node = add(&mut h, 300.0, 200.0, "Catalogue");
    press(&mut h, "Edit Table...");
    press(&mut h, "Paste Table");
    let area = h
        .get_all_by_role(eframe::egui::accesskit::Role::MultilineTextInput)
        .next()
        .expect("a place for the table");
    area.click();
    h.run_steps(2);
    let table = "Name\tBore (mm)\tMass (g)\nG20\t8\t31,5\nG30\t10\t\n";
    h.event(Event::Paste(table.into()));
    h.run_steps(3);
    // Nothing is taken before it is said.
    assert!(catalogue(&h, node).items.is_empty());
    h.get_by_label("2 items, 2 columns");
    press(&mut h, "Use This Table");
    let c = catalogue(&h, node);
    assert_eq!(c.items.len(), 2);
    assert_eq!(c.cell(1, 1), None, "not known, not 0");
    // Another item, by its line above the table.
    h.get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, "name of an item")
        .click();
    h.run_steps(2);
    type_keys(&mut h, "G40");
    press(&mut h, "Add Item");
    assert_eq!(catalogue(&h, node).items[2].name, "G40");
    key(&mut h, Key::Escape);
}
