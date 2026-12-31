// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Project 3D Elements and snapping to the solid
//! (docs/design/sketch-projection.md): the dialog started from the ribbon with
//! an edge clicked in the view, and a line whose first click lands near a
//! corner of the support face.

use super::tests::{click_at, harness, press, rectangle_sketch};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::sketch::{LinkKind, SketchEntity};
use kangal_core::DVec3;

/// A 40 x 20 x 20 block and a sketch on its top face, viewed normal to it.
pub(crate) fn sketch_on_top_face(h: &mut Harness<'static, App>) {
    rectangle_sketch(h);
    press(h, "Finish Sketch");
    h.run_steps(60);
    press(h, "Pad");
    press(h, "OK");
    click_at(h, egui::pos2(300.0, 700.0));
    press(h, "Sketch");
    let inside = h.state().viewport.screen_of(DVec3::new(20.0, 10.0, 20.0));
    click_at(h, inside);
    assert!(h.state().session.cx.active_sketch.is_some());
    h.run_steps(60);
    // Close enough to see the snap symbols.
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
}

pub(crate) fn screen(h: &Harness<'static, App>, p: DVec3) -> egui::Pos2 {
    h.state().viewport.screen_of(p)
}

#[test]
fn project_3d_opens_its_dialog_from_the_ribbon_and_takes_an_edge() {
    let mut h = harness();
    sketch_on_top_face(&mut h);
    press(&mut h, "Project 3D Elements");
    assert_eq!(h.state().session.active_id(), Some("project_3d"));
    // The dialog is open at once with its box and its note.
    h.get_by_label("Projection");
    h.get_by_label("Select the elements to project");
    // The front top edge, clicked in the view.
    let on_edge = screen(&h, DVec3::new(20.0, 0.0, 20.0));
    click_at(&mut h, on_edge);
    h.get_by_label("OK adds the elements to the sketch");
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert!(!sketch.links.is_empty());
    assert!(sketch.links.iter().all(|l| l.kind == LinkKind::Projection));
}

#[test]
fn a_click_near_a_face_corner_snaps_to_it_without_projecting() {
    let mut h = harness();
    sketch_on_top_face(&mut h);
    press(&mut h, "Line");
    let corner = screen(&h, DVec3::new(40.0, 20.0, 20.0));
    click_at(&mut h, corner + egui::vec2(3.0, -2.0));
    let inside = screen(&h, DVec3::new(25.0, 12.0, 20.0));
    click_at(&mut h, inside);
    let s = &h.state().session;
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    // The snap places the line's start on the corner, nothing more.
    assert!(sketch.links.is_empty(), "nothing is projected");
    assert_eq!(sketch.elements.len(), 1, "only the line");
    let plane = s.cx.sketch_plane(s.cx.active_sketch.unwrap()).unwrap();
    let SketchEntity::Line { a, .. } = sketch.elements[0].curve else {
        panic!("a line")
    };
    assert!(plane
        .point(a, 0.0)
        .abs_diff_eq(DVec3::new(40.0, 20.0, 20.0), 1e-9));
    assert!(
        sketch.constraints.is_empty(),
        "no constraint with the solid"
    );
}

fn in_sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(5);
}

/// The large buttons of MODIFY (no menu open).
fn modify_large(h: &Harness<'static, App>) -> Vec<&'static str> {
    let group = kangal_core::ribbon::ribbon_group("tb_modify").unwrap();
    h.state()
        .session
        .ribbon_pinned(group)
        .iter()
        .map(|i| i.key())
        .collect()
}

/// Project 3D Elements is a basic Sketcher operation, so the 3D
/// Geometry tool is a large button of MODIFY by default, and its tick in the
/// MODIFY menu hides and shows it.
#[test]
fn project_3d_is_large_in_modify_and_its_tick_hides_and_shows_it() {
    use kangal_core::i18n::Lang;
    let mut h = harness();
    in_sketcher(&mut h);
    let count = |h: &Harness<'static, App>| h.query_all_by_label("Project 3D Elements").count();
    assert!(modify_large(&h).contains(&"fam_3d_geometry"));
    assert_eq!(count(&h), 1, "the large button, by default");
    let pin = super::ribbon_menu::pin_label(Lang::En, "fam_3d_geometry");
    // The box steps large -> small -> menu (ADR-0006).
    press(&mut h, "MODIFY");
    press(&mut h, &pin);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!modify_large(&h).contains(&"fam_3d_geometry"));
    assert_eq!(count(&h), 1, "a small button now");
    press(&mut h, "MODIFY");
    press(&mut h, &pin);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(count(&h), 0, "unticked: in the menu only");

    press(&mut h, "MODIFY");
    press(&mut h, &pin);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(modify_large(&h).contains(&"fam_3d_geometry"));
    assert_eq!(count(&h), 1, "ticked again: large in the ribbon");
    // The button starts the tool.
    press(&mut h, "Project 3D Elements");
    assert_eq!(h.state().session.active_id(), Some("project_3d"));
}

/// Offset takes an edge of the solid clicked in the view, with point
/// propagation the whole loop of the support face; a click inside the face then
/// gives the side, a click on another edge adds it.
#[test]
fn offset_takes_an_edge_of_the_solid_and_follows_the_face_loop() {
    let mut h = harness();
    sketch_on_top_face(&mut h);
    press(&mut h, "Offset");
    assert_eq!(h.state().session.active_id(), Some("offset"));
    // Point propagation.
    {
        let s = &mut h.state_mut().session;
        let options = match s
            .dialog()
            .unwrap()
            .iter()
            .find(|f| f.key == "f_propagation")
            .unwrap()
            .value
        {
            kangal_core::command::FieldValue::Choice { options, .. } => options,
            other => panic!("{other:?}"),
        };
        s.set_field(
            "f_propagation",
            kangal_core::command::FieldValue::Choice {
                options,
                selected: 2,
            },
        );
        s.set_field("f_distance", kangal_core::command::FieldValue::Length(4.0));
    }
    h.run_steps(3);
    let on_edge = screen(&h, DVec3::new(20.0, 0.0, 20.0));
    click_at(&mut h, on_edge);
    assert_eq!(h.state().session.cx.held.len(), 1, "the edge is in the box");
    let inside = screen(&h, DVec3::new(20.0, 10.0, 20.0));
    click_at(&mut h, inside);
    assert_eq!(
        h.state().session.cx.held.len(),
        1,
        "a click inside is the side"
    );
    assert_eq!(h.state().session.rubber().len(), 4, "the whole loop");
    // Another edge clicked joins the box.
    let right = screen(&h, DVec3::new(40.0, 10.0, 20.0));
    click_at(&mut h, right);
    assert_eq!(h.state().session.cx.held.len(), 2);
    click_at(&mut h, right);
    assert_eq!(
        h.state().session.cx.held.len(),
        1,
        "clicked again, it leaves"
    );
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.error, None);
    let sketch = s.cx.doc.sketch(s.cx.active_sketch.unwrap()).unwrap();
    assert_eq!(sketch.links.len(), 4, "the face loop, projected");
    let standard = sketch
        .elements
        .iter()
        .filter(|e| e.role == kangal_core::sketch::ElementRole::Standard)
        .count();
    assert_eq!(standard, 4, "the offset loop");
}

/// The value of an offset across a narrow wall sits outside the gap, on a
/// leader, where a double-click reaches it (to type a value or link a
/// parameter).
#[test]
fn the_offset_value_of_a_narrow_wall_is_outside_the_gap_and_double_clicks() {
    let mut h = harness();
    sketch_on_top_face(&mut h);
    let sketch = h.state().session.cx.active_sketch.unwrap();
    {
        let s = &mut h.state_mut().session;
        assert!(s.run("offset"));
        let options = match s
            .dialog()
            .unwrap()
            .iter()
            .find(|f| f.key == "f_propagation")
            .unwrap()
            .value
        {
            kangal_core::command::FieldValue::Choice { options, .. } => options,
            other => panic!("{other:?}"),
        };
        s.set_field(
            "f_propagation",
            kangal_core::command::FieldValue::Choice {
                options,
                selected: 2,
            },
        );
        s.set_field("f_distance", kangal_core::command::FieldValue::Length(1.5));
    }
    h.run_steps(3);
    let (edge, inside) = (
        screen(&h, DVec3::new(20.0, 0.0, 20.0)),
        screen(&h, DVec3::new(20.0, 10.0, 20.0)),
    );
    click_at(&mut h, edge);
    click_at(&mut h, inside);
    press(&mut h, "OK");
    let id = {
        let s = &h.state().session;
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .find(|c| matches!(c.kind, kangal_core::sketch::ConstraintKind::Offset { .. }))
            .unwrap()
            .id
    };
    let at = h
        .state()
        .viewport
        .symbol_position(&h.state().session, id)
        .unwrap();
    // The first link is one of the face's sides; its gap on screen is the
    // band between the side and its copy.
    let gaps = [
        (
            screen(&h, DVec3::new(20.0, 0.0, 20.0)),
            screen(&h, DVec3::new(20.0, 1.5, 20.0)),
        ),
        (
            screen(&h, DVec3::new(40.0, 10.0, 20.0)),
            screen(&h, DVec3::new(38.5, 10.0, 20.0)),
        ),
        (
            screen(&h, DVec3::new(20.0, 20.0, 20.0)),
            screen(&h, DVec3::new(20.0, 18.5, 20.0)),
        ),
        (
            screen(&h, DVec3::new(0.0, 10.0, 20.0)),
            screen(&h, DVec3::new(1.5, 10.0, 20.0)),
        ),
    ];
    // Not in the band between a side and its copy, near the middle of the
    // side where the dimension is.
    for (side, copy) in gaps {
        let n = (copy - side).normalized();
        let across = (at - side).dot(n);
        let along = (at - side).dot(n.rot90()).abs();
        let width = (copy - side).length();
        assert!(
            !(along < 40.0 && across > -6.0 && across < width + 6.0),
            "the value {at:?} sits in the gap {side:?} {copy:?}"
        );
    }
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(button(pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("dimension_edit"));
}
