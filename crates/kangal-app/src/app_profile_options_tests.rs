// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Profile's options in its settings window and of the drag from
//! the end of the chain that draws a tangent arc, through real clicks and drags.

use super::tests::{click_at, harness, on_xy, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::sketch::{ConstraintKind, Element, SketchEntity};
use kangal_core::DVec2;

fn sketcher(h: &mut Harness<'static, App>) {
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
}

fn click_xy(h: &mut Harness<'static, App>, x: f64, y: f64) {
    let pos = on_xy(h, x, y);
    click_at(h, pos);
}

fn elements(h: &Harness<'static, App>) -> Vec<Element> {
    let s = &h.state().session;
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .elements
        .clone()
}

fn tangents(h: &Harness<'static, App>) -> usize {
    let s = &h.state().session;
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .constraints
        .iter()
        .filter(|c| matches!(c.kind, ConstraintKind::Tangent { .. }))
        .count()
}

fn arc_center(e: &Element) -> DVec2 {
    match e.curve {
        SketchEntity::Arc { center, .. } => center,
        ref other => panic!("not an arc: {other:?}"),
    }
}

/// A real mouse drag: press, move in steps, release.
fn mouse_drag(h: &mut Harness<'static, App>, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(2);
    h.event(button(from, true));
    h.run_steps(1);
    for k in 1..=10 {
        h.event(egui::Event::PointerMoved(from.lerp(to, k as f32 / 10.0)));
        h.run_steps(1);
    }
    h.event(button(to, false));
    h.run_steps(3);
}

#[test]
fn profile_options_in_the_settings_window_change_the_next_segment_and_keep_profile() {
    let mut h = harness();
    sketcher(&mut h);
    // No command: no options.
    assert!(h.query_by_label("Profile: Tangent Arc").is_none());
    press(&mut h, "Profile");
    click_xy(&mut h, 0.0, 0.0);
    click_xy(&mut h, 30.0, 0.0);
    // The options are in the settings window, the button of the current one
    // is on; the values of the step are below it in the same window.
    let line = h.get_by_label("Segment: Profile: Line");
    assert_eq!(
        line.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    let window = h.state().settings.rect;
    assert!(
        window.contains_rect(line.rect()),
        "{window:?} {:?}",
        line.rect()
    );
    let bar = h.state().bar.rect;
    assert!(!bar.intersects(line.rect()), "{bar:?} {:?}", line.rect());
    assert!(window.contains_rect(bar), "{bar:?} in {window:?}");
    assert!(bar.top() >= line.rect().bottom(), "{bar:?}");
    press(&mut h, "Segment: Profile: Tangent Arc");
    assert_eq!(h.state().session.active_id(), Some("profile"));
    assert_eq!(h.state().session.checked("profile_tangent_arc"), Some(true));
    click_xy(&mut h, 30.0, 20.0);
    let e = elements(&h);
    assert_eq!(e.len(), 2);
    assert!(arc_center(&e[1]).distance(DVec2::new(30.0, 10.0)) < 1e-6);
    assert_eq!(tangents(&h), 1);
    // After the arc: Line again.
    assert_eq!(h.state().session.checked("profile_line"), Some(true));
    press(&mut h, "Segment: Profile: Three Point Arc");
    assert_eq!(h.state().session.active_id(), Some("profile"));
    click_xy(&mut h, 20.0, 30.0);
    click_xy(&mut h, 10.0, 20.0);
    let e = elements(&h);
    assert_eq!(e.len(), 3);
    assert!(matches!(e[2].curve, SketchEntity::Arc { .. }));
    assert_eq!(tangents(&h), 1, "a three point arc is not tangent");
    assert_eq!(h.state().session.active_id(), Some("profile"));
    // The SKETCH PALETTE menu does not list them: they are rows of this window.
    press(&mut h, "SKETCH PALETTE");
    assert!(h
        .query_all_by_label("Profile: Tangent Arc")
        .next()
        .is_none());
}

#[test]
fn a_drag_from_the_end_of_a_profile_in_the_view_draws_a_tangent_arc() {
    let mut h = harness();
    sketcher(&mut h);
    press(&mut h, "Profile");
    click_xy(&mut h, 0.0, 0.0);
    click_xy(&mut h, 30.0, 0.0);
    let (from, to) = (on_xy(&h, 30.0, 0.0), on_xy(&h, 30.0, 20.0));
    mouse_drag(&mut h, from, to);
    let s = &h.state().session;
    assert_eq!(
        s.active_id(),
        Some("profile"),
        "the drag does not end Profile"
    );
    let e = elements(&h);
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(arc_center(&e[1]).distance(DVec2::new(30.0, 10.0)) < 1e-6);
    assert_eq!(tangents(&h), 1);
    // Then a click draws a line from the arc's end.
    click_xy(&mut h, 0.0, 20.0);
    let e = elements(&h);
    assert!(matches!(e[2].curve, SketchEntity::Line { .. }));
    // A drag that does not start on the end draws nothing.
    let (a, b) = (on_xy(&h, -20.0, -20.0), on_xy(&h, -40.0, -30.0));
    mouse_drag(&mut h, a, b);
    assert_eq!(elements(&h).len(), 3);
    assert_eq!(h.state().session.active_id(), Some("profile"));
}

/// A press and release with the hand moving a little (more than egui's click
/// distance) while a command runs is still a click; a long drag no command
/// takes means nothing.
#[test]
fn a_shaky_click_still_places_a_point_and_a_long_drag_does_not() {
    let mut h = harness();
    sketcher(&mut h);
    press(&mut h, "Line");
    let a = on_xy(&h, 10.0, 10.0);
    mouse_drag(&mut h, a, a + egui::vec2(8.0, 3.0));
    assert_eq!(h.state().session.active_id(), Some("line"));
    assert_eq!(
        h.state().session.live_fields().len(),
        4,
        "the shaky click gave the first point (length and angle now shown)"
    );
    // A long drag with no taker: no second point, nothing drawn.
    let b = on_xy(&h, 40.0, 10.0);
    mouse_drag(&mut h, b, b + egui::vec2(60.0, 40.0));
    assert!(elements(&h).is_empty());
    assert_eq!(h.state().session.active_id(), Some("line"));
    // A shaky second click draws the line.
    mouse_drag(&mut h, b, b + egui::vec2(-5.0, 7.0));
    assert_eq!(elements(&h).len(), 1);
    assert_eq!(h.state().session.active_id(), None);
}
