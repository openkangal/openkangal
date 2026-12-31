// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of Shaft and Groove: the ribbon buttons, the dialog with its
//! selection boxes, an axis line clicked in the view.

use super::tests::{click_at, harness, press};
use super::App;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;
use kangal_core::sketch::{ElementId, ElementRole, SketchEntity};
use kangal_core::{DVec2, DVec3};
use std::f64::consts::PI;

/// A sketch on the xy plane: the rectangle [x0, x1] x [y0, y1] (elements
/// 1..=4) and, when `axis`, the sketch's Axis along its y axis (element 5).
/// Leaves the Sketcher with the sketch selected.
pub(super) fn profile_sketch(s: &mut Session, r: [f64; 4], axis: bool) -> FeatureId {
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let [x0, y0, x1, y1] = r;
    let p = [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ];
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    for i in 0..4 {
        sketch.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    if axis {
        let e = sketch.add(SketchEntity::Line {
            a: DVec2::new(0.0, -10.0),
            b: DVec2::new(0.0, 60.0),
        });
        sketch.set_role(e, ElementRole::Axis);
    }
    s.run("exit_sketch");
    sk
}

fn volume(h: &Harness<'static, App>) -> f64 {
    let s = &h.state().session;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.build.shapes[0].mesh.volume()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 5e-3 * b
}

#[test]
fn shaft_from_the_ribbon_takes_the_sketch_axis() {
    let mut h = harness();
    profile_sketch(&mut h.state_mut().session, [10.0, 0.0, 20.0, 30.0], true);
    h.run_steps(60);
    press(&mut h, "Shaft");
    h.get_by_label("Shaft Definition");
    h.get_by_label("First angle");
    h.get_by_label("Second angle");
    // The Axis box shows what it holds.
    h.get_by_label("Sketch.1\\Axis.5");
    assert!(h.state().session.preview.is_some(), "a live preview");
    press(&mut h, "OK");
    assert!(close(volume(&h), PI * 300.0 * 30.0));
    h.get_by_label("Shaft.1");
    assert_eq!(h.state().session.active_id(), None);
}

#[test]
fn the_axis_box_takes_a_sketch_line_clicked_in_the_view() {
    let mut h = harness();
    // No Axis element: the left side of the rectangle (element 4, x = 0)
    // becomes the axis, clicked in the view.
    let sk = profile_sketch(&mut h.state_mut().session, [0.0, 0.0, 15.0, 30.0], false);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    press(&mut h, "Shaft");
    // The prompt says what to pick; a missing input is not a note.
    h.get_by_label("Select the axis: a line of the profile's sketch, a reference line, a straight edge or a cylindrical face");
    let at = h.state().viewport.screen_of(DVec3::new(0.0, 15.0, 0.0));
    click_at(&mut h, at);
    let axis = h
        .state()
        .session
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_revolve_axis")
        .unwrap()
        .value;
    assert_eq!(
        axis,
        FieldValue::Slot {
            filled: Some(Pick::Element(sk, ElementId(4))),
            active: false
        }
    );
    h.get_by_label("Sketch.1\\Line.4");
    press(&mut h, "OK");
    assert!(close(volume(&h), PI * 225.0 * 30.0));
}

#[test]
fn a_line_of_the_hidden_sketch_is_the_axis_while_a_shaft_is_redefined() {
    let mut h = harness();
    let sk = profile_sketch(&mut h.state_mut().session, [0.0, 0.0, 15.0, 30.0], false);
    h.state_mut().session.run("fit_all");
    h.run_steps(60);
    press(&mut h, "Shaft");
    let at = h.state().viewport.screen_of(DVec3::new(0.0, 15.0, 0.0));
    click_at(&mut h, at);
    press(&mut h, "OK");
    assert!(h.state().session.cx.doc.feature(sk).unwrap().hidden);
    // Redefine: the Axis box is emptied and takes the right side of the
    // rectangle (element 2, x = 15), clicked in the view although the sketch
    // is in the hidden space.
    let shaft = h.state().session.cx.doc.state.features.last().unwrap().id;
    h.state_mut().session.activate(shaft);
    h.state_mut().session.set_field(
        "f_revolve_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    h.run_steps(10);
    let at = h.state().viewport.screen_of(DVec3::new(15.0, 15.0, 0.0));
    click_at(&mut h, at);
    h.get_by_label("Sketch.1\\Line.2");
    press(&mut h, "OK");
    let kind = &h.state().session.cx.doc.feature(shaft).unwrap().kind;
    let kangal_core::doc::FeatureKind::Shaft(rev) = kind else {
        panic!("a shaft: {kind:?}");
    };
    assert_eq!(rev.axis, ElementId(2));
    assert!(close(volume(&h), PI * 225.0 * 30.0));
    assert!(h.state().session.cx.doc.feature(sk).unwrap().hidden);
}

#[test]
fn groove_from_the_ribbon_cuts_the_body() {
    let mut h = harness();
    let s = &mut h.state_mut().session;
    profile_sketch(s, [0.0, 0.0, 20.0, 40.0], true);
    s.run("shaft");
    s.ok();
    profile_sketch(s, [15.0, 10.0, 25.0, 20.0], true);
    h.run_steps(60);
    // Groove is a small button beside the large ones.
    press(&mut h, "Groove");

    h.get_by_label("Groove Definition");
    press(&mut h, "OK");
    let ring = PI * (400.0 - 225.0) * 10.0;
    assert!(close(volume(&h), PI * 400.0 * 40.0 - ring));
    h.get_by_label("Groove.1");
}
