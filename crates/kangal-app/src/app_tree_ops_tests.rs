// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of the specification tree operations (features.md §15): Reorder,
//! Deactivate / Activate, Copy / Paste and Parents/Children driven from the
//! tree's context menu.

use super::shaft_tests::profile_sketch;
use super::tests::{harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;

fn id_of(h: &Harness<'static, App>, name: &str) -> FeatureId {
    let s = &h.state().session;
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// PartBody: Pad.1 (40 x 20 x 10 below the xy plane) and two square
/// pockets, Pocket.1 and Pocket.2.
pub(super) fn block_with_two_pockets(s: &mut Session) {
    profile_sketch(s, [0.0, 0.0, 40.0, 20.0], false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(0.0));
    s.set_field("f_length2", FieldValue::Length(10.0));
    s.ok();
    for x in [8.0, 28.0] {
        profile_sketch(s, [x, 6.0, x + 6.0, 12.0], false);
        s.run("pocket");
        s.set_field("f_length", FieldValue::Length(5.0));
        s.ok();
    }
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.click_empty();
}

fn context(h: &mut Harness<'static, App>, row: &str, entry: &str) {
    h.get_by_label(row).click_secondary();
    h.run_steps(3);
    if h.query_all_by_label(entry).next().is_some() {
        press(h, entry);
    } else {
        // An entry with a shortcut (Ctrl+C) is labelled with it; the
        // first match is the entry itself (Paste comes before Paste
        // Special).
        h.query_all_by_label_contains(entry)
            .next()
            .expect("the menu entry")
            .click();
    }
    h.run_steps(3);
}

#[test]
fn reorder_from_the_tree_context_menu_moves_the_feature() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    context(&mut h, "Pocket.2", "Reorder...");
    assert_eq!(h.state().session.active_id(), Some("reorder"));
    // The dialog's Feature box holds Pocket.2; a click in the tree fills After.
    h.get_by_label("Pad.1").click();
    h.run_steps(3);
    press(&mut h, "OK");
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    let (pad, p1, p2) = (
        id_of(&h, "Pad.1"),
        id_of(&h, "Pocket.1"),
        id_of(&h, "Pocket.2"),
    );
    let at = |id| h.state().session.cx.doc.index(id).unwrap();
    assert!(
        at(pad) < at(p2) && at(p2) < at(p1),
        "Pocket.2 now comes first"
    );
}

#[test]
fn deactivate_from_the_tree_context_menu_strikes_the_name_through() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    let p2 = id_of(&h, "Pocket.2");
    let before = h.state().session.cx.build.shapes[0].mesh.volume();
    context(&mut h, "Pocket.2", "Deactivate");
    let s = &h.state().session;
    assert!(s.cx.doc.feature(p2).unwrap().deactivated);
    assert!(
        s.cx.build.shapes[0].mesh.volume() > before + 100.0,
        "its cut is gone"
    );
    assert!(s.update_diagnosis().is_none(), "deactivated is no failure");
    context(&mut h, "Pocket.2", "Activate");
    assert!(!h.state().session.cx.doc.feature(p2).unwrap().deactivated);
}

#[test]
fn copy_and_paste_from_the_tree_context_menu_adds_a_copy() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    context(&mut h, "Pocket.1", "Copy");
    context(&mut h, "PartBody", "Paste");
    h.get_by_label("Pocket.3");
    let s = &h.state().session;
    let copy = id_of(&h, "Pocket.3");
    assert_eq!(s.cx.doc.body_of(copy), s.cx.doc.main_body());
    // The copy lies where the first one is: nothing is left to remove there.
    assert_eq!(s.cx.build.error(copy), Some("warn_removes_nothing"));
    assert_eq!(s.cx.build.errors.len(), 1, "{:?}", s.cx.build.errors);
}

#[test]
fn the_parents_children_window_recentres_on_a_double_click() {
    let mut h = harness();
    block_with_two_pockets(&mut h.state_mut().session);
    h.run_steps(10);
    context(&mut h, "Pocket.1", "Parents/Children...");
    let pocket = id_of(&h, "Pocket.1");
    let sketch = id_of(&h, "Sketch.2");
    assert_eq!(
        h.state().session.parents_children().map(|p| p.center),
        Some(pocket)
    );
    h.get_by_label("Parents and Children");
    // The window's box of Sketch.2 (the tree has a row of the same name
    // before it).
    let at = h
        .query_all_by_label("Sketch.2")
        .map(|n| n.rect())
        .find(|r| (r.width() - 120.0).abs() < 0.5 && (r.height() - 26.0).abs() < 0.5)
        .expect("the window's box")
        .center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(2);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    for pressed in [true, false, true, false] {
        h.event(button(pressed));
    }
    h.run_steps(3);
    let pc = h.state().session.parents_children().expect("still open");
    assert_eq!(pc.center, sketch);
    assert_eq!(pc.children, vec![pocket]);
    press(&mut h, "Close");
    assert!(h.state().session.parents_children().is_none());
}

#[test]
fn change_sketch_support_from_the_tree_context_menu_moves_the_pocket() {
    let mut h = harness();
    {
        let s = &mut h.state_mut().session;
        block_with_two_pockets(s);
        // Plane.1, the xy plane offset 2, in a geometrical set.
        assert!(s.run("insert_geometrical_set"));
        s.ok();
        s.click_empty();
        assert!(s.run("ref_plane"));
        s.set_field(
            "f_pl_type",
            FieldValue::Choice {
                options: kangal_commands::commands::REF_PLANE_TYPES,
                selected: 0,
            },
        );
        let xy =
            s.cx.doc
                .state
                .features
                .iter()
                .find(|f| f.name == "xy plane")
                .unwrap()
                .id;
        s.click(xy, false);
        s.set_field("f_pl_offset", FieldValue::Length(2.0));
        s.ok();
        assert_eq!(s.error, None);
        s.click_empty();
    }
    h.run_steps(10);
    let before = h.state().session.cx.build.shapes[0].mesh.volume();
    context(&mut h, "Sketch.2", "Change Sketch Support...");
    assert_eq!(h.state().session.active_id(), Some("change_sketch_support"));
    h.get_by_label("Sketch Positioning");
    // The Sketch box holds Sketch.2; a click on Plane.1 in the tree fills
    // Reference.
    h.get_by_label("Plane.1").click();
    h.run_steps(3);
    press(&mut h, "OK");
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    let (sketch, plane) = (id_of(&h, "Sketch.2"), id_of(&h, "Plane.1"));
    assert_eq!(
        s.cx.doc.sketch(sketch).unwrap().support,
        kangal_core::sketch::Support::Plane(plane)
    );
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    // Pocket.1 (6 x 6, 5 deep) now starts 2 above the block: it cuts 3.
    let after = s.cx.build.shapes[0].mesh.volume();
    assert!(
        (after - before - 36.0 * 2.0).abs() < 1e-6,
        "{before} -> {after}"
    );
}

/// A sketch opens closed; its box shows its AbsoluteAxis (Origin, HDirection,
/// VDirection), its geometry and its constraints. A click
/// on a row selects the sketch; a double-click edits it.
#[test]
fn a_sketch_in_the_tree_opens_onto_its_axis_geometry_and_constraints() {
    let mut h = harness();
    let sk = profile_sketch(&mut h.state_mut().session, [0.0, 0.0, 40.0, 20.0], false);
    {
        let s = &mut h.state_mut().session;
        let line = s.cx.doc.sketch(sk).unwrap().elements[0].id;
        s.cx.doc.checkpoint();
        s.cx.doc.sketch_mut(sk).unwrap().constrain(
            kangal_core::sketch::ConstraintKind::Horizontal {
                line: kangal_core::sketch::Ref::curve(line),
            },
        );
        s.cx.doc.state.number_constraints();
    }
    h.run_steps(5);
    assert!(
        h.query_all_by_label("AbsoluteAxis").next().is_none(),
        "closed at first"
    );
    press(&mut h, "Expand Sketch.1");
    h.run_steps(5);
    for row in [
        "AbsoluteAxis",
        "Origin",
        "HDirection",
        "VDirection",
        "Geometry",
        "Line.1",
        "Line.4",
        "Constraints",
        "Parallelism.1",
    ] {
        assert!(h.query_all_by_label(row).next().is_some(), "{row}");
    }
    h.get_by_label("Line.1").click();
    h.run_steps(3);
    let s = &h.state().session;
    assert!(s
        .cx
        .selection
        .contains(&kangal_core::command::SelItem::Feature(sk)));
    press(&mut h, "Collapse Sketch.1");
    h.run_steps(5);
    assert!(h.query_all_by_label("AbsoluteAxis").next().is_none());
}
