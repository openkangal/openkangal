// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clusters and the user's own blocks driven like a user (docs/design/
//! artisan-core.md §19): a cluster looked into and saved to the library, and
//! placed again from the drawer beside the canvas.

use super::artisan_canvas_tests::{add, big, drag, graph};
use super::harness_parts_tests::{double_click, right_click, H};
use super::tests::{menu, press};
use eframe::egui::Modifiers;
use egui_kittest::kittest::Queryable as _;
use kangal_core::artisan::engine::NodeId;
use kangal_core::artisan_cluster::CLUSTER;
use kangal_core::options::{table::BLOCKS_FOLDER, RowValue};

/// The clusters on the canvas.
fn clusters(h: &H) -> Vec<NodeId> {
    let nodes = graph(h).graph.nodes;
    let own = nodes.into_iter().filter(|n| n.ty == CLUSTER);
    own.map(|n| n.id).collect()
}

/// Takes `entry` in the menu of block `node`.
fn take(h: &mut H, node: NodeId, entry: &str) {
    let at = h.state().artisan_canvas.node_screen(node).unwrap();
    right_click(h, at.center_top() + eframe::egui::vec2(0.0, 8.0));
    press(h, entry);
    h.run_steps(5);
}

#[test]
fn a_cluster_goes_to_the_library_and_comes_back_from_it() {
    let mut h = big();
    let folder = RowValue::Text("/firm/blocks".into());
    let options = &mut h.state_mut().session.cx.options;
    options.set(&BLOCKS_FOLDER, &folder).unwrap();
    menu(&mut h, "Tools", "Artisan Graph");
    h.run_steps(5);
    let node = add(&mut h, 420.0, 200.0, "math.add@1");
    take(&mut h, node, "Make Cluster");
    let made = clusters(&h)[0];

    // Its inside, by a double-click below the ports, and back.
    let at = h.state().artisan_canvas.node_screen(made).unwrap();
    double_click(&mut h, at.center());
    h.run_steps(5);
    press(&mut h, "Back");
    h.run_steps(5);
    assert!(h.state().artisan_canvas.node_screen(made).is_some());

    take(&mut h, made, "Save to Library...");
    press(&mut h, "Save Block");
    h.run_steps(10);
    let there = |h: &H| h.state().session.block_library().blocks().len();
    assert_eq!(there(&h), 1);

    press(&mut h, "Library");
    h.run_steps(5);
    let row = h.get_by_role_and_label(eframe::egui::accesskit::Role::Button, "Cluster");
    let row = row.rect().center();
    let to = h.state().artisan_canvas.rect().center();
    drag(&mut h, row, to, Modifiers::default());
    h.run_steps(5);
    assert_eq!(clusters(&h).len(), 2);
}
