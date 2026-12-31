// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Measure: both commands from the INSPECT group's Measure
//! family, elements clicked in the view, readings in the generic dialog. The
//! window draws the overlay the core describes; it computes nothing.

use super::tests::{click_at, harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::session::Session;
use kangal_core::{DVec2, DVec3};

/// The reference part, built through session events: a plate 80 x 50 x 20
/// with a hole of diameter 20 at (40, 25), nothing selected, fitted.
pub(super) fn plate_with_hole(s: &mut Session) {
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.run("rectangle");
    s.point(DVec2::new(0.0, 0.0), 0.0);
    s.point(DVec2::new(80.0, 50.0), 0.0);
    s.run("circle");
    s.point(DVec2::new(40.0, 25.0), 0.0);
    s.point(DVec2::new(50.0, 25.0), 0.0);
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    s.click_empty();
    s.run("fit_all");
}

/// A point on the wall of the hole that faces the camera, near the top.
pub(super) fn hole_wall(h: &Harness<'static, App>) -> DVec3 {
    let d = h.state().viewport.view_direction();
    let radial = DVec2::new(d.x, d.y).normalize();
    DVec3::new(40.0 + 10.0 * radial.x, 25.0 + 10.0 * radial.y, 17.0)
}

/// A point in the middle of the side face (x = 0 or x = 80) that faces the
/// camera, and the distance from it to the hole.
pub(super) fn visible_side(h: &Harness<'static, App>) -> DVec3 {
    let d = h.state().viewport.view_direction();
    let x = if d.x < 0.0 { 80.0 } else { 0.0 };
    DVec3::new(x, 25.0, 10.0)
}

fn reading(h: &Harness<'static, App>, key: &str) -> f64 {
    let fields = h.state().session.dialog().expect("a dialog");
    match fields.iter().find(|f| f.key == key).map(|f| f.value) {
        Some(FieldValue::Reading { value, .. }) => value,
        other => panic!("{key}: {other:?}"),
    }
}

fn click_on(h: &mut Harness<'static, App>, p: DVec3) {
    let at = h.state().viewport.screen_of(p);
    click_at(h, at);
}

/// The overlay's depth test: the face of the plate that looks at the camera
/// hides nothing, the opposite one is hidden by the plate.
#[test]
fn a_point_behind_the_plate_is_hidden_and_one_on_its_front_is_not() {
    let mut h = harness();
    plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    let front = visible_side(&h);
    let behind = DVec3::new(80.0 - front.x, front.y, front.z);
    let vp = &h.state().viewport;
    let s = &h.state().session;
    assert!(!vp.is_hidden(s, front), "the side that faces the camera");
    assert!(vp.is_hidden(s, behind), "the far side");
    // In front of the plate, in the air.
    let air = front + (front - behind).normalize() * 30.0;
    assert!(!vp.is_hidden(s, air));
}

#[test]
fn measure_item_reads_the_hole_clicked_in_the_view() {
    let mut h = harness();
    plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Measure Item");
    assert_eq!(h.state().session.active_id(), Some("measure_item"));
    // The dialog opens at once with its selection box.
    h.get_by_label("Element");
    h.get_by_label("Select an element");
    let wall = hole_wall(&h);
    click_on(&mut h, wall);
    h.get_by_label("Cylindrical face");
    h.get_by_label("10 mm");
    h.get_by_label("20 mm");
    h.get_by_label("Exact");
    assert_eq!(reading(&h, "f_m_radius"), 10.0);
    // The main value is drawn beside the element.
    assert_eq!(h.state().session.overlay().labels[0].1, "R 10 mm");
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
    assert!(!h.state().session.cx.doc.can_redo());
}

#[test]
fn measure_between_a_side_and_the_hole_clicked_in_the_view() {
    let mut h = harness();
    plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    // The family button shows Measure Between first.
    press(&mut h, "Measure Between");
    assert_eq!(h.state().session.active_id(), Some("measure_between"));
    h.get_by_label("First element");
    h.get_by_label("Second element");
    h.get_by_label("Select two elements");
    let side = visible_side(&h);
    click_on(&mut h, side);
    let wall = hole_wall(&h);
    click_on(&mut h, wall);
    assert!((reading(&h, "f_m_distance") - 30.0).abs() < 1e-9);
    assert!(h.query_all_by_label("30 mm").count() >= 1);
    h.get_by_label("Minimum distance");
    let overlay = h.state().session.overlay();
    assert_eq!(overlay.points.len(), 2);
    assert_eq!(overlay.lines.len(), 1);
    assert_eq!(overlay.labels[0].1, "30 mm");
    // Esc closes it; nothing is left over the view.
    h.key_press(eframe::egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    assert!(h.state().session.overlay().is_empty());
}

#[test]
fn measure_modes_are_switched_in_the_dialog_and_keep_the_element() {
    let mut h = harness();
    plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Measure Item");
    assert_eq!(h.state().session.active_id(), Some("measure_item"));
    let wall = hole_wall(&h);
    click_on(&mut h, wall);
    h.get_by_label("Cylindrical face");
    // The mode row is in the dialog; its buttons are named `Mode: ...`.
    h.get_by_label("Mode: Measure Between").click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("measure_between"));
    h.get_by_label("Second element");
    assert!(h.state().session.cx.held.len() == 1);
    // The key M goes back to Item with the element still in its box.
    h.key_press(eframe::egui::Key::M);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("measure_item"));
    h.get_by_label("Cylindrical face");
}

/// Keep measure: the check box in the dialog, OK, the measure in the tree; a
/// double-click on its row opens the dialog again.
#[test]
fn keep_measure_puts_the_measure_in_the_tree_and_a_double_click_reopens_it() {
    let mut h = harness();
    plate_with_hole(&mut h.state_mut().session);
    h.run_steps(60);
    press(&mut h, "Measure Item");
    let wall = hole_wall(&h);
    click_on(&mut h, wall);
    assert!((reading(&h, "f_m_radius") - 10.0).abs() < 1e-9);
    h.get_by_label("Keep measure").click();
    h.run_steps(3);
    press(&mut h, "OK");
    h.run_steps(5);
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert_eq!(s.kept_measures().len(), 1);
    // A double-click on the row.
    let pos = h.get_by_label("Measure.1").rect().center();
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("measure_item"));
    assert!((reading(&h, "f_m_radius") - 10.0).abs() < 1e-9);
}

/// Measure Between takes a line of a sketch shown in Part Design, clicked in
/// the view, and measures the hole's axis in the "Any geometry, infinite"
/// selection mode.
#[test]
fn measure_between_takes_a_shown_sketch_line_and_the_infinite_mode() {
    use kangal_core::measure::Selection;
    let mut h = harness();
    // A sketch line on the xy plane on the camera's side of the plate (a
    // sketch behind a face cannot be picked): y = 65 when the eye is on +y,
    // else y = -15; either way 40 from the hole's axis at y = 25.
    let y = if h.state().viewport.view_direction().y < 0.0 {
        65.0
    } else {
        -15.0
    };
    {
        let s = &mut h.state_mut().session;
        plate_with_hole(s);
        s.run("sketch");
        let xy = s.cx.doc.state.features[0].id;
        s.click(xy, false);
        s.run("line");
        s.point(DVec2::new(0.0, y), 0.0);
        s.point(DVec2::new(80.0, y), 0.0);
        s.run("exit_sketch");
        s.click_empty();
        s.run("fit_all");
    }
    h.run_steps(60);
    press(&mut h, "Measure Between");
    assert_eq!(h.state().session.active_id(), Some("measure_between"));
    h.get_by_label("Selection 1 mode");
    h.get_by_label("Selection 2 mode");
    let wall = hole_wall(&h);
    click_on(&mut h, wall);
    click_on(&mut h, DVec3::new(40.0, y, 0.0));
    // Any geometry: the wall of the hole is 40 - 10 from the line.
    assert!((reading(&h, "f_m_distance") - 30.0).abs() < 1e-9);
    // Any geometry, infinite (as the list reports a choice): the axis.
    for key in ["f_m_selection_1", "f_m_selection_2"] {
        h.state_mut().session.set_field(
            key,
            FieldValue::Choice {
                options: Selection::OPTIONS,
                selected: Selection::Infinite.index(),
            },
        );
    }
    h.run_steps(3);
    assert!((reading(&h, "f_m_distance") - 40.0).abs() < 1e-9);
    // The selection modes are stored with a kept measure, so it can be kept.
    h.get_by_label("Keep measure");
    press(&mut h, "OK");
    assert_eq!(h.state().session.active_id(), None);
}
