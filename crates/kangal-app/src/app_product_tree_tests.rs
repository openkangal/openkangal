// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tree of a product with many components (docs/design/product-tree.md)
//! as a user drives it: a fold opened by a click, the selected one shown,
//! the width dragged, names cut, the filter, a long tree.

use super::assembly_tests::{product_by_clicks, saved_parts};
use super::prefs::{MemoryPrefs, Prefs as _, INTERFACE_KEY};
use super::tests::*;
use super::*;
use crate::files::MemoryFiles;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::product::{view_id, Placement};
use serde_json::json;

type H = Harness<'static, App>;

/// A bracket and six bolts.
fn bolted() -> H {
    bolted_in(&MemoryPrefs::default())
}

fn bolted_in(prefs: &MemoryPrefs) -> H {
    let files = MemoryFiles::default();
    saved_parts(&files);
    let app = App::with_files(Box::new(files.clone())).with_prefs(Box::new(prefs.clone()));
    let mut h = harness_app(app, egui::vec2(1280.0, 800.0));
    let mut parts = vec!["Bracket"];
    parts.extend(["Bolt"; 6]);
    product_by_clicks(&mut h, &files, &parts);
    h.state_mut().session.click_empty();
    h.run_steps(3);
    h
}

fn components(h: &H) -> Vec<u64> {
    let s = &h.state().session;
    let product = s.active_document().expect("a product");
    s.components(product).iter().map(|c| c.id).collect()
}

fn select(h: &mut H, c: u64) {
    h.state_mut().session.click(view_id(c, 0), false);
    h.run_steps(3);
}

fn tree_right(h: &H) -> f32 {
    h.state().bar.tree.expect("the tree").right()
}

#[test]
fn a_click_opens_equal_neighbours_and_a_selected_one_is_shown() {
    let mut h = bolted();
    assert!(h.query_by_label("Bracket (Bracket.1)").is_some());
    assert!(h.query_by_label("Bolt (Bolt.4)").is_none(), "folded");
    // Selected in the view: its own row stands below the closed line.
    let fourth = components(&h)[4];
    select(&mut h, fourth);
    assert!(h.query_by_label("Bolt (Bolt.4)").is_some());
    assert!(h.query_by_label("Bolt (Bolt.5)").is_none());
    h.state_mut().session.click_empty();
    h.run_steps(3);
    assert!(h.query_by_label("Bolt (Bolt.4)").is_none());

    press(&mut h, "6 x Bolt");
    for n in 1..=6 {
        assert!(h.query_by_label(&format!("Bolt (Bolt.{n})")).is_some());
    }
    press(&mut h, "6 x Bolt");
    assert!(h.query_by_label("Bolt (Bolt.1)").is_none());
    // Switched off, every one has its row.
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("tree_fold", &json!(false)));
    h.run_steps(3);
    assert!(h.query_by_label("Bolt (Bolt.6)").is_some());
}

#[test]
fn all_of_a_line_are_hidden_and_selected_at_once() {
    let mut h = bolted();
    let hidden = |h: &H| {
        let rows = h.state().session.product_tree();
        let bolts = rows.iter().filter(|r| r.text.starts_with("Bolt ("));
        bolts.filter(|r| r.hidden).count()
    };
    let choose = |h: &mut H, entry: &str| {
        h.get_by_label("6 x Bolt").click_secondary();
        h.run_steps(5);
        press(h, entry);
        h.run_steps(5);
    };
    choose(&mut h, "Hide These");
    assert_eq!(hidden(&h), 6);
    choose(&mut h, "Show These");
    assert_eq!(hidden(&h), 0);
    choose(&mut h, "Select These");
    assert_eq!(h.state().session.selected_components().len(), 6);
    // The line says it: no rows below it.
    assert!(h.query_by_label("Bolt (Bolt.1)").is_none());
}

#[test]
fn the_edge_is_dragged_and_the_width_kept() {
    let prefs = MemoryPrefs::default();
    let mut h = bolted_in(&prefs);
    let left = h.state().bar.tree.unwrap().left();
    let y = h.state().bar.tree.unwrap().center().y;
    let camera = h.state().viewport.screen_of(kangal_core::DVec3::ZERO);
    let width = |h: &H| h.state().session.interface().number("tree_width") as f32;
    let edge = egui::pos2(left + width(&h) + 3.0, y);
    drag(&mut h, edge, edge + egui::vec2(-120.0, 0.0));
    h.run_steps(3);
    assert!((width(&h) - 200.0).abs() < 8.0, "{}", width(&h));
    // The model has not moved, and the next run has the width.
    let now = h.state().viewport.screen_of(kangal_core::DVec3::ZERO);
    assert!((now - camera).length() < 1e-3);
    assert!(prefs.get(INTERFACE_KEY).unwrap().contains("tree_width"));

    // However wide it is asked for, half of the view stays the model's.
    let interface = h.state_mut().session.interface_mut();
    assert!(interface.set("tree_width", &json!(900)));
    h.run_steps(3);
    let view = h.state().viewport.rect();
    assert!(tree_right(&h) < view.center().x + 20.0);
}

#[test]
fn a_long_name_stays_within_the_tree() {
    let mut h = bolted();
    let long = "Socket head cap screw ISO 4762 - M3 x 10 - 8.8, zinc plated.1";
    let bracket = components(&h)[0];
    let s = &mut h.state_mut().session;
    let product = s.cx.doc.product_mut().unwrap();
    product.component_mut(bracket).unwrap().instance = long.to_owned();
    h.run_steps(3);
    // Whoever reads the window gets the whole name.
    let whole = format!("Bracket ({long})");
    let row = h.get_by_label(&whole).rect();
    let left = h.state().bar.tree.unwrap().left();
    let width = h.state().session.interface().number("tree_width") as f32;
    assert!(row.right() <= left + width, "{row} in {width}");
    // Wide enough, or in a panel or window: the same rows.
    for place in ["left", "right", "window", "view"] {
        let interface = h.state_mut().session.interface_mut();
        assert!(interface.set("tree_place", &json!(place)));
        h.run_steps(5);
        assert!(h.query_by_label(&whole).is_some(), "{place}");
        assert!(h.query_by_label("6 x Bolt").is_some(), "{place}");
    }
}

#[test]
fn what_is_typed_leaves_its_rows_and_enter_selects() {
    let mut h = bolted();
    assert!(h.state_mut().session.run("tree_filter"));
    h.run_steps(3);
    let typing = |h: &mut H, text: &str| {
        h.get_by_role_and_label(egui::Role::TextInput, "Filter the Tree")
            .type_text(text);
        h.run_steps(3);
    };
    typing(&mut h, "brack");
    assert!(h.query_by_label("Bracket (Bracket.1)").is_some());
    assert!(h.query_by_label("6 x Bolt").is_none());
    h.key_press(Key::Enter);
    h.run_steps(3);
    let bracket = components(&h)[0];
    assert_eq!(h.state().session.selected_components(), [bracket]);
    typing(&mut h, "xyz");
    assert!(h.query_by_label("No row has these words").is_some());
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.interface().tree_filter(), None);
    assert!(h.query_by_label("6 x Bolt").is_some());
    assert_eq!(
        h.state().session.selected_components(),
        [bracket],
        "Esc is the box's alone"
    );
}

#[test]
fn a_part_is_filtered_too() {
    let mut h = harness();
    assert!(h.state_mut().session.run("tree_filter"));
    let interface = h.state_mut().session.interface_mut();
    interface.set_tree_filter(Some("yz".to_owned()));
    h.run_steps(3);
    assert!(h.query_by_label("yz plane").is_some());
    assert!(h.query_by_label("xy plane").is_none());
}

/// Three hundred bolts, opened: drawn as far as they are in sight, and the
/// one selected in the view comes into sight.
#[test]
fn a_long_tree_is_drawn_where_it_is_seen() {
    let mut h = bolted();
    let bolt = components(&h)[1];
    let s = &mut h.state_mut().session;
    let product = s.cx.doc.product_mut().unwrap();
    for _ in 0..294 {
        product.copy_component(bolt, Placement::IDENTITY);
    }
    s.sync_products();
    h.run_steps(3);
    press(&mut h, "300 x Bolt");
    h.run_steps(3);
    let drawn = |h: &H| {
        let rows = h.query_all_by(|n| n.label().is_some_and(|l| l.starts_with("Bolt (Bolt.")));
        rows.count()
    };
    let some = drawn(&h);
    assert!((10..150).contains(&some), "{some}");
    assert!(h.query_by_label("Bolt (Bolt.300)").is_none());
    let last = *components(&h).last().unwrap();
    select(&mut h, last);
    h.run_steps(30);
    let row = h.get_by_label("Bolt (Bolt.300)").rect();
    assert!(h.state().bar.tree.unwrap().contains(row.center()), "{row}");
    // So many components have the filter's box without being asked.
    let role = egui::Role::TextInput;
    let _box = h.get_by_role_and_label(role, "Filter the Tree");
}
