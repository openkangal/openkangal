// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of selecting (docs/design/selection.md): the shapes of the
//! trap, its rule, the list of what is under the cursor, a trap into the box
//! of a dialog, and a group in the tree.

use super::tests::{click_at, drag, harness, on_xy, press, rectangle_sketch};
use super::tree_ops_tests::block_with_two_pockets;
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{SelFilter, SelItem};
use kangal_core::DVec3;

fn elements(h: &Harness<'static, App>) -> usize {
    let cx = &h.state().session.cx;
    cx.selected_elements(cx.active_sketch.expect("a sketch is open"))
        .len()
}

fn on(h: &Harness<'static, App>, x: f64, y: f64, z: f64) -> egui::Pos2 {
    h.state().viewport.screen_of(DVec3::new(x, y, z))
}

fn button(pos: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    }
}

#[test]
fn a_polygon_trap_takes_what_lies_in_the_outline() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    h.state_mut().session.run("trap_polygon");
    // A triangle around the left side of the rectangle (0..40 x 0..20); the
    // click on the first corner closes it.
    let corners = [(-6.0, -12.0), (6.0, 10.0), (-6.0, 32.0)];
    for (x, y) in corners {
        let p = on_xy(&h, x, y);
        click_at(&mut h, p);
        // Two corners are no double-click.
        h.run_steps(40);
    }
    assert_eq!(elements(&h), 0, "not closed yet");
    let first = on_xy(&h, -6.0, -12.0);
    click_at(&mut h, first);
    assert_eq!(elements(&h), 1);
    // The next trap is a rectangle again.
    assert_eq!(
        h.state().session.checked("trap_polygon"),
        Some(false),
        "one polygon, then the rectangle"
    );
}

#[test]
fn a_free_hand_trap_follows_the_cursor() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    h.state_mut().session.run("trap_free_hand");
    let way = [
        (-6.0, -5.0),
        (6.0, -5.0),
        (6.0, 10.0),
        (6.0, 25.0),
        (-6.0, 25.0),
    ];
    let points: Vec<_> = way.iter().map(|(x, y)| on_xy(&h, *x, *y)).collect();
    let none = egui::Modifiers::default();
    h.event(egui::Event::PointerMoved(points[0]));
    h.run_steps(2);
    h.event(button(points[0], true, none));
    h.run_steps(1);
    for w in points.windows(2) {
        for k in 1..=8 {
            h.event(egui::Event::PointerMoved(w[0].lerp(w[1], k as f32 / 8.0)));
            h.run_steps(1);
        }
    }
    h.event(button(points[4], false, none));
    h.run_steps(2);
    assert_eq!(elements(&h), 1, "the left side");
}

#[test]
fn a_trap_takes_what_lies_outside() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    let (a, b) = (on_xy(&h, -5.0, -5.0), on_xy(&h, 10.0, 25.0));
    // The left side is inside, the top and the bottom cross, the right side
    // is outside.
    h.state_mut().session.run("trap_outside");
    drag(&mut h, a, b);
    assert_eq!(elements(&h), 1);
    h.state_mut().session.run("trap_outside_intersecting");
    drag(&mut h, a, b);
    assert_eq!(elements(&h), 3);
}

#[test]
fn a_trap_above_geometry_starts_on_an_element() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    h.state_mut().session.run("trap_above_geometry");
    let steps = h.state().session.cx.doc.can_undo();
    // From the middle of the top side, past the left side's lower end.
    let (a, b) = (on_xy(&h, 20.0, 20.0), on_xy(&h, -6.0, -6.0));
    drag(&mut h, a, b);
    assert_eq!(h.state().session.cx.doc.can_undo(), steps, "nothing moved");
    assert!(elements(&h) >= 1);
}

#[test]
fn a_trap_can_leave_out_what_is_behind() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(60);
    // Faces instead of features.
    h.state_mut().session.run("filter_feature");
    let corners: Vec<_> = [0.0, 40.0]
        .into_iter()
        .flat_map(|x| [0.0, 20.0].map(|y| (x, y)))
        .flat_map(|(x, y)| [0.0, -10.0].map(|z| (x, y, z)))
        .map(|(x, y, z)| on(&h, x, y, z))
        .collect();
    let all = egui::Rect::from_points(&corners).expand(15.0);
    drag(&mut h, all.left_top(), all.right_bottom());
    let through = h.state().session.cx.selection.len();
    h.state_mut().session.run("trap_visible_only");
    drag(&mut h, all.left_top(), all.right_bottom());
    let seen = h.state().session.cx.selection.len();
    assert!(seen > 0 && seen < through, "{seen} of {through}");
}

#[test]
fn alt_click_lists_what_is_under_the_cursor() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(60);
    let p = on(&h, 20.0, 3.0, 0.0);
    let alt = egui::Modifiers::ALT;
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(2);
    h.event(egui::Event::ModifiersChanged(alt));
    h.event(button(p, true, alt));
    h.run_steps(1);
    h.event(button(p, false, alt));
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::default()));
    h.run_steps(3);
    h.get_by_label("Under the cursor");
    assert!(h.state().session.cx.selection.is_empty(), "nothing yet");
    // The second row is behind the first.
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.cx.selection.len(), 1);
    assert!(h.query_by_label("Under the cursor").is_none());
}

#[test]
fn a_trap_fills_the_waiting_box_of_a_dialog() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Edge Fillet");
    assert_eq!(
        h.state().session.request().pick,
        Some(SelFilter::EdgeOrFace)
    );
    let rim = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)].map(|(x, y)| on(&h, x, y, 0.0));
    let all = egui::Rect::from_points(&rim).expand(6.0);
    drag(&mut h, all.left_top(), all.right_bottom());
    let s = &h.state().session;
    assert_eq!(s.active_id(), Some("edge_fillet"), "the command goes on");
    let held = s.held_in_box();
    assert!(held.len() >= 4, "{}", held.len());
    assert!(held.iter().all(|i| matches!(i, SelItem::Sub { .. })));
}

#[test]
fn a_group_is_a_row_of_the_tree() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    {
        let s = &mut h.state_mut().session;
        let pockets: Vec<_> = ["Pocket.1", "Pocket.2"]
            .iter()
            .filter_map(|n| s.cx.doc.state.features.iter().find(|f| f.name == *n))
            .map(|f| SelItem::Feature(f.id))
            .collect();
        s.select_items(pockets, kangal_core::selecting::SelectOp::Replace);
        assert!(s.run("group"));
        s.set_field_text("f_group_name", "Windows");
        s.ok();
        s.click_empty();
    }
    h.run_steps(5);
    h.get_by_label("Windows").click();
    h.run_steps(3);
    assert_eq!(h.state().session.cx.selected_features().count(), 2);
    // Closed, its features are out of the tree.
    h.get_by_label("Collapse Windows").click();
    h.run_steps(3);
    assert!(h.query_by_label("Pocket.1").is_none());
}
