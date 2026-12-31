// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Zoom Area, Swap Visible Space and Point by Using Coordinates,
//! driven like a user: the View menu, the navigation bar, the mouse.

use super::chamfer_tests::block;
use super::tests::{click_at, drag, harness, menu, on_xy, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use kangal_core::command::FieldValue;
use kangal_core::DVec3;

#[test]
fn zoom_area_zooms_to_the_dragged_rectangle() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    let view = h.state().viewport.rect();
    let p = DVec3::new(40.0, 10.0, 10.0);
    let q = DVec3::new(0.0, 10.0, 10.0);
    let gap = |h: &egui_kittest::Harness<'static, App>| {
        let (a, b) = (
            h.state().viewport.screen_of(p),
            h.state().viewport.screen_of(q),
        );
        a.distance(b)
    };
    let before = gap(&h);
    // From the View menu; the tool waits for a rectangle.
    menu(&mut h, "View", "Zoom Area");
    assert_eq!(h.state().session.active_id(), Some("zoom_area"));
    // A rectangle around the point, a quarter of the view wide.
    let at = h.state().viewport.screen_of(p);
    let size = egui::vec2(view.width() / 4.0, view.height() / 4.0);
    let rect = egui::Rect::from_center_size(at, size);
    drag(&mut h, rect.left_top(), rect.right_bottom());
    h.run_steps(90);
    assert_eq!(h.state().session.active_id(), None, "one-shot");
    // The middle of the rectangle is now the middle of the view, and the
    // model is four times larger (the rectangle filled the view's width).
    let now = h.state().viewport.screen_of(p);
    assert!(
        now.distance(view.center()) < 4.0,
        "{now:?} {:?}",
        view.center()
    );
    let ratio = gap(&h) / before;
    assert!((ratio - 4.0).abs() < 0.2, "{ratio}");
}

#[test]
fn zoom_area_ends_with_a_click_or_esc_and_leaves_the_view() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    let p = DVec3::new(40.0, 10.0, 10.0);
    let before = h.state().viewport.screen_of(p);
    menu(&mut h, "View", "Zoom Area");
    // A click is a rectangle too small to zoom to.
    let view = h.state().viewport.rect();
    click_at(&mut h, view.center());
    assert_eq!(h.state().session.active_id(), None);
    h.run_steps(30);
    assert!(h.state().viewport.screen_of(p).distance(before) < 0.5);
    // Esc cancels.
    menu(&mut h, "View", "Zoom Area");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), None);
    assert!(h.state().viewport.screen_of(p).distance(before) < 0.5);
}

#[test]
fn zoom_area_works_in_the_sketcher() {
    let mut h = harness();
    super::tests::rectangle_sketch(&mut h);
    h.run_steps(30);
    let (a, b) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 40.0, 20.0));
    let view = h.state().viewport.rect();
    let gap = a.distance(b);
    menu(&mut h, "View", "Zoom Area");
    let (c, d) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 20.0, 10.0));
    drag(&mut h, c, d);
    h.run_steps(90);
    assert!(h.state().session.cx.active_sketch.is_some());
    let (a2, b2) = (on_xy(&h, 0.0, 0.0), on_xy(&h, 40.0, 20.0));
    assert!(a2.distance(b2) > 1.5 * gap, "zoomed in");
    assert!(
        view.contains(on_xy(&h, 10.0, 5.0)),
        "the rectangle's middle"
    );
}

#[test]
fn swap_visible_space_shows_the_hidden_body_and_hide_show_returns_it() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.run_steps(60);
    let body = h.state().session.cx.build.shapes[0].feature;
    // Hide the body: select it, then the navigation bar's button.
    h.state_mut().session.click(body, false);
    press(&mut h, "Hide/Show");
    assert!(h.state().session.visible().solids.is_empty());
    // Swap: the hidden body is the only solid, and the button is checked.
    press(&mut h, "Swap Visible Space");
    assert!(h.state().session.space_swapped());
    assert_eq!(h.state().session.visible().solids.len(), 1);
    h.run_steps(5);
    // Pick it in the view and show it again.
    let on_body = h.state().viewport.screen_of(DVec3::new(20.0, 0.0, 7.0));
    click_at(&mut h, on_body);
    assert!(
        // The pad is picked; Hide/Show works on its body.
        h.state().session.cx.selected_features().next().is_some(),
        "a hidden element is pickable in the swapped space"
    );
    press(&mut h, "Hide/Show");
    assert!(
        h.state().session.visible().solids.is_empty(),
        "it left the swapped space"
    );
    press(&mut h, "Swap Visible Space");
    assert!(!h.state().session.space_swapped());
    assert_eq!(h.state().session.visible().solids.len(), 1, "shown again");
}

#[test]
fn point_by_coordinates_is_a_mode_of_the_point_tool() {
    let mut h = harness();
    press(&mut h, "Sketch");
    press(&mut h, "xy plane");
    h.run_steps(60);
    // The one Point button; the mode is chosen in the settings window.
    press(&mut h, "Point by Clicking");
    assert_eq!(h.state().session.active_id(), Some("point"));
    h.get_by_label("Mode: Point by Using Coordinates").click();
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("point_coordinates"));
    // The dialog: reference note, coordinate system, H and V.
    h.get_by_label("Measured from");
    h.get_by_label("the sketch origin");
    h.get_by_label("Coordinates");
    h.get_by_label("H");
    h.get_by_label("V");
    let s = &mut h.state_mut().session;
    s.set_field("pc_h", FieldValue::Length(15.0));
    s.set_field("pc_v", FieldValue::Length(5.0));
    h.run_steps(3);
    press(&mut h, "OK");
    let s = &h.state().session;
    let sketch = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch(sketch).unwrap();
    assert!(sk.elements.iter().any(|e| matches!(
        e.curve,
        kangal_core::sketch::SketchEntity::Point { p } if p.distance(kangal_core::DVec2::new(15.0, 5.0)) < 1e-9
    )));
    assert_eq!(sk.constraints.len(), 2, "the H and V dimensions");
}

/// The arrows of the part origin: picked in the view and hidden with
/// Hide/Show, brought back from the swapped space, and switched with View >
/// Origin Axes without selecting them.
#[test]
fn origin_arrows_hide_with_hide_show_and_view_origin_axes() {
    let mut h = harness();
    h.run_steps(60);
    // A third along the Z arrow, on screen.
    let at = |h: &egui_kittest::Harness<'static, App>| {
        let vp = &h.state().viewport;
        let (o, tip) = (vp.screen_of(DVec3::ZERO), vp.screen_of(DVec3::Z));
        o + (tip - o).normalized() * 30.0
    };
    let picked = |h: &egui_kittest::Harness<'static, App>| {
        h.state()
            .viewport
            .pick_text(&h.state().session, at(h))
            .contains("Frame")
    };
    assert!(picked(&h), "the Z arrow is under the cursor");
    let p = at(&h);
    click_at(&mut h, p);
    press(&mut h, "Hide/Show");
    assert!(!h.state().session.visible().origin_axes);
    assert!(!picked(&h), "hidden: not picked in the shown space");
    // The swapped space shows them: pick one and show the three again.
    press(&mut h, "Swap Visible Space");
    h.run_steps(5);
    assert!(h.state().session.visible().origin_axes);
    assert!(picked(&h));
    let p = at(&h);
    click_at(&mut h, p);
    press(&mut h, "Hide/Show");
    press(&mut h, "Swap Visible Space");
    assert!(h.state().session.visible().origin_axes, "shown again");
    // The View menu entry, with nothing selected; undo brings them back.
    menu(&mut h, "View", "Origin Axes");
    assert!(!h.state().session.visible().origin_axes);
    assert_eq!(h.state().session.checked("view_origin_axes"), Some(false));
    press(&mut h, "Undo");
    assert!(h.state().session.visible().origin_axes);
}
