// SPDX-License-Identifier: AGPL-3.0-or-later
//! A click on a ribbon menu row never reaches the 3D view under it: the
//! command starts with empty selection boxes, also when the row is
//! double-clicked and the second press lands where the menu was.

use super::chamfer_tests::block;
use super::tests::{harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;

fn faces(h: &Harness<'static, App>) -> Option<String> {
    let rows = h.state().session.dialog().expect("the dialog is open");
    match &rows.iter().find(|f| f.key == "f_draft_angle_faces")?.value {
        FieldValue::Slot { filled, .. } => filled.map(|p| format!("{p:?}")),
        other => Some(format!("{other:?}")),
    }
}

/// The menu row of `label` (the widest node of that name: a small button
/// has the same name).
fn row(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    h.get_all_by_label(label)
        .map(|n| n.rect())
        .max_by(|a, b| a.width().total_cmp(&b.width()))
        .unwrap()
}

fn slow_click(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(3);
    h.event(button(true));
    h.run_steps(4);
    h.event(button(false));
    h.run_steps(4);
}

#[test]
fn draft_angle_from_the_modify_menu_starts_with_an_empty_faces_box() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(30);
    // Zoom in so the part lies under the menu.
    h.state_mut().viewport.zoom_for_tests(6.0);
    h.run_steps(30);
    press(&mut h, "MODIFY");
    let at = row(&h, "Draft Angle").center();
    let under = h.state().viewport.pick_text(&h.state().session, at);
    assert!(
        under.contains("Sub"),
        "a face lies under the menu row: {under}"
    );
    slow_click(&mut h, at);
    assert_eq!(h.state().session.active_id(), Some("draft_angle"));
    assert_eq!(faces(&h), None, "nothing picked through the menu");
    assert!(h.state().session.cx.selection.is_empty());
}

/// A double-click on the row (a habit from other CAD programs): the first click starts the
/// command and closes the menu, the second lands on the view where the menu
/// was. It must not pick the face there.
#[test]
fn a_double_click_on_a_menu_row_does_not_pick_through_it() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(30);
    h.state_mut().viewport.zoom_for_tests(6.0);
    h.run_steps(30);
    press(&mut h, "MODIFY");
    let at = row(&h, "Draft Angle").center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(2);
    // A few frames between the events, as a real double-click has.
    for pressed in [true, false, true, false] {
        h.event(button(pressed));
        h.run_steps(3);
        eprintln!(
            "{pressed} {:?} {:?}",
            h.state().session.active_id(),
            h.ctx.input(|i| i.time)
        );
    }
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("draft_angle"));
    assert_eq!(faces(&h), None, "nothing picked through the menu");
    assert!(h.state().session.cx.selection.is_empty());
}
