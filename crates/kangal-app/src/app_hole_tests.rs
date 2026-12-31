// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Hole: started from the group menu, placed by a click on a face
//! of the body at the clicked point.

use super::tests::{click_at, drag, harness, press};
use super::App;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::session::Session;
use kangal_core::sketch::SketchEntity;
use kangal_core::{DVec2, DVec3};

/// A 60 x 40 x 20 block on the xy plane (Pad.1).
pub(super) fn block(s: &mut Session) {
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let p = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)].map(|(x, y)| DVec2::new(x, y));
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    for i in 0..4 {
        sketch.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    s.click_empty();
}

/// Starts Hole from the CREATE group's menu (it also has a large button;
/// the lower of the widgets named Hole is the menu entry).
fn start_hole(h: &mut Harness<'static, App>) {
    press(h, "CREATE");
    let entry = h
        .get_all_by_label("Hole")
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .expect("Hole is in the group menu");
    entry.click();
    h.run_steps(3);
}

#[test]
fn a_click_on_the_top_face_places_a_hole_there() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.state_mut().session.run("view_top");
    h.run_steps(60);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    start_hole(&mut h);
    assert_eq!(h.state().session.active_id(), Some("hole"));
    h.get_by_label("Hole Definition");
    let at = DVec3::new(20.0, 15.0, 20.0);
    let pos = h.state().viewport.screen_of(at);
    click_at(&mut h, pos);
    // The Position box holds the clicked point, exactly on the face.
    let s = &h.state().session;
    let rows = s.dialog().expect("the dialog stays open");
    let position = rows.iter().find(|f| f.key == "f_hole_position").unwrap();
    let FieldValue::Slot {
        filled: Some(Pick::Point(p)),
        ..
    } = position.value
    else {
        panic!("{position:?}")
    };
    assert_eq!(p.z, 20.0, "on the exact plane of the face");
    assert!((p - at).length() < 0.5, "where the click was: {p}");
    assert!(s.preview.is_some(), "the preview shows the hole");
    press(&mut h, "OK");
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let volume = s.cx.build.shapes[0].mesh.volume();
    let expected = 48000.0 - std::f64::consts::PI * 25.0 * 10.0;
    assert!((volume - expected).abs() < 1e-3 * expected, "{volume}");
    h.get_by_label("Hole.1");
}

/// Hole on the top face at (20, 15, 20), Positioning sketch pressed in the
/// dialog, the point dragged to `to`, Finish Sketch: all by the mouse.
fn hole_through_positioning_sketch(h: &mut Harness<'static, App>, to: DVec3) {
    block(&mut h.state_mut().session);
    h.state_mut().session.run("view_top");
    h.run_steps(60);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    start_hole(h);
    let at = DVec3::new(20.0, 15.0, 20.0);
    let pos = h.state().viewport.screen_of(at);
    click_at(h, pos);
    press(h, "Positioning sketch");
    h.run_steps(60);
    {
        let s = &h.state().session;
        assert!(s.cx.active_sketch.is_some(), "the positioning sketch opens");
        assert_eq!(s.parked_id(), Some("hole"));
        assert!(s.dialog().is_none());
    }
    assert!(
        h.query_by_label("Hole Definition").is_none(),
        "the dialog is not drawn while the sketch is edited"
    );
    let (from, target) = {
        let vp = &h.state().viewport;
        (vp.screen_of(at), vp.screen_of(to))
    };
    drag(h, from, target);
    h.run_steps(5);
    press(h, "Finish Sketch");
    h.run_steps(60);
}

#[test]
fn finish_sketch_brings_the_hole_dialog_back() {
    let mut h = harness();
    let to = DVec3::new(45.0, 28.0, 20.0);
    hole_through_positioning_sketch(&mut h, to);
    let s = &h.state().session;
    assert_eq!(s.cx.active_sketch, None);
    assert_eq!(s.active_id(), Some("hole"), "the dialog is back");
    let rows = s.dialog().expect("the dialog is back");
    let position = rows.iter().find(|f| f.key == "f_hole_position").unwrap();
    let FieldValue::Slot {
        filled: Some(Pick::Point(p)),
        ..
    } = position.value
    else {
        panic!("{position:?}")
    };
    assert!((p - to).length() < 0.5, "the dragged place: {p}");
    h.get_by_label("Hole Definition");
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let volume = s.cx.build.shapes[0].mesh.volume();
    let expected = 48000.0 - std::f64::consts::PI * 25.0 * 10.0;
    assert!((volume - expected).abs() < 1e-3 * expected, "{volume}");
    h.get_by_label("Hole.1");
    // One undo step takes the hole and its sketch away.
    let features = s.cx.doc.state.features.len();
    h.state_mut().session.run("undo");
    h.run_steps(3);
    assert_eq!(h.state().session.cx.doc.state.features.len(), features - 2);
}

#[test]
fn cancel_after_the_positioning_sketch_leaves_no_hole() {
    let mut h = harness();
    hole_through_positioning_sketch(&mut h, DVec3::new(45.0, 28.0, 20.0));
    h.get_by_label("Hole Definition");
    press(&mut h, "Cancel");
    h.run_steps(3);
    let s = &h.state().session;
    assert_eq!(s.active_id(), None);
    assert!(
        !s.cx
            .doc
            .state
            .features
            .iter()
            .any(|f| f.name.starts_with("Hole")),
        "no hole"
    );
    // The block's sketch, its pad, and nothing else.
    let sketches =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, kangal_core::doc::FeatureKind::Sketch(_)))
            .count();
    assert_eq!(sketches, 1, "no positioning sketch");
}

/// The dialog's number row `key`.
fn length(h: &Harness<'static, App>, key: &str) -> f64 {
    match h
        .state()
        .session
        .dialog()
        .and_then(|rows| rows.into_iter().find(|f| f.key == key).map(|f| f.value))
    {
        Some(FieldValue::Length(v)) => v,
        other => panic!("{key}: {other:?}"),
    }
}

#[test]
fn the_thread_size_is_chosen_from_the_metric_list_and_fills_the_values() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.state_mut().session.run("view_top");
    h.run_steps(60);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    start_hole(&mut h);
    let at = h.state().viewport.screen_of(DVec3::new(20.0, 15.0, 20.0));
    click_at(&mut h, at);
    press(&mut h, "Threaded");
    h.run_steps(3);
    h.get_by_label("Thread standard");
    assert!(h.query_by_label("Thread size").is_none(), "None: no sizes");
    // The Thread standard list is the last list of the dialog.
    let last_combo = |h: &Harness<'static, App>| {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .last()
            .expect("a list")
            .rect()
            .center()
    };
    let pos = last_combo(&h);
    click_at(&mut h, pos);
    h.run_steps(3);
    press(&mut h, "Metric Thick Pitch");
    h.run_steps(3);
    h.get_by_label("Thread size");
    // The size list is now the last one: pick M8.
    let pos = last_combo(&h);
    click_at(&mut h, pos);
    h.run_steps(3);
    press(&mut h, "M8");
    h.run_steps(3);
    assert_eq!(length(&h, "f_thread_diameter"), 8.0);
    assert_eq!(length(&h, "f_thread_pitch"), 1.25);
    assert_eq!(length(&h, "f_hole_diameter"), 6.75);
    press(&mut h, "OK");
    let s = &h.state().session;
    assert_eq!(s.error, None);
    let hole = s.cx.doc.state.features.last().unwrap();
    let kangal_core::doc::FeatureKind::Hole(hole) = &hole.kind else {
        panic!("not a hole")
    };
    assert_eq!(
        hole.thread.standard,
        kangal_core::doc::ThreadStandard::MetricCoarse
    );
    assert_eq!((hole.thread.diameter, hole.diameter), (8.0, 6.75));
}

#[test]
fn double_clicking_the_positioning_point_opens_its_definition() {
    let mut h = harness();
    block(&mut h.state_mut().session);
    h.state_mut().session.run("view_top");
    h.run_steps(60);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    start_hole(&mut h);
    let at = DVec3::new(20.0, 15.0, 20.0);
    let pos = h.state().viewport.screen_of(at);
    click_at(&mut h, pos);
    press(&mut h, "Positioning sketch");
    h.run_steps(60);
    assert!(h.state().session.cx.active_sketch.is_some());
    // Two clicks on the point: its definition opens (H and V).
    let pos = h.state().viewport.screen_of(at);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false, true, false] {
        h.event(button(pressed));
        h.run_steps(1);
    }
    h.run_steps(3);
    assert_eq!(h.state().session.active_id(), Some("point_edit"));
    h.get_by_label("Point Definition");
    let (hh, vv) = (length(&h, "pc_h"), length(&h, "pc_v"));
    assert!(
        (hh - 20.0).abs() < 0.5 && (vv - 15.0).abs() < 0.5,
        "{hh} {vv}"
    );
    h.state_mut()
        .session
        .set_field("pc_h", FieldValue::Length(30.0));
    h.state_mut()
        .session
        .set_field("pc_v", FieldValue::Length(25.0));
    press(&mut h, "OK");
    press(&mut h, "Finish Sketch");
    h.run_steps(60);
    assert_eq!(h.state().session.active_id(), Some("hole"));
    press(&mut h, "OK");
    let s = &h.state().session;
    let id = s.cx.doc.state.features.last().unwrap().id;
    let kangal_core::doc::FeatureKind::Hole(hole) = s.cx.doc.feature(id).unwrap().kind.clone()
    else {
        panic!()
    };
    let sketch = s.cx.doc.sketch(hole.sketch).unwrap();
    let (_, p) = kangal_core::hole::point_of(sketch).unwrap();
    let p = s.cx.sketch_plane(hole.sketch).unwrap().point(p, 0.0);
    assert!(
        p.abs_diff_eq(DVec3::new(30.0, 25.0, 20.0), 1e-6),
        "the typed place: {p}"
    );
}
