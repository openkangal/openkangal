// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cam from a Lift, driven like a user.

use super::modify_tests::{elements, sketcher};
use crate::command::FieldValue;
use crate::common::plates::id_of;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// Up 20 in 120 degrees, held to 180, back in 120, held: under a plate the cam
/// is 40 high at the beginning and 60 while it is held (methods, Q53).
#[test]
fn a_cam_lifts_its_follower_as_the_table_says() {
    let mut s = sketcher();
    let undo = s.cx.doc.undo_depth();
    assert!(s.run("sketch_cam"));
    s.set_field_text("f_cam_table", "0\t0\n120\t20\n180\t20\n300\t0");
    let flat = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    s.set_field("f_cam_follower", flat);
    s.set_field("f_cam_kept", FieldValue::Bool(false));
    // It would come to a point.
    s.set_field("f_cam_base", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, Some("err_cam_sharp"));
    s.error = None;
    s.set_field("f_cam_base", FieldValue::Length(40.0));
    let note = s.field_text("f_cam_note");
    assert!(note.contains("32.16") && note.contains("17.9"), "{note}");
    let axis = DVec2::new(5.0, 7.0);
    s.point(axis, 0.0);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), undo + 1);
    let made = elements(&s).last().unwrap().curve.clone();
    let SketchEntity::Spline { points, closed, .. } = &made else {
        panic!("a spline")
    };
    assert!(closed);
    for (angle, high) in [(0.0, 40.0), (135.0, 60.0), (315.0, 40.0)] {
        let turn = DVec2::from_angle(f64::to_radians(angle));
        let heights = points.iter().map(|p| turn.rotate(*p - axis).y);
        let most = heights.fold(0.0, f64::max);
        assert!((most - high).abs() < 1e-6, "{angle}: {most}");
    }
}

/// A pad on a cam that is kept. Under a plate its area is half the integral of
/// h^2 - h'^2 over the turn, h the base radius and the lift: from 40 to 50 it
/// grows by 900 pi and ten times the integral of the lift, 20 pi.
#[test]
fn a_kept_cam_follows_its_table() {
    let mut s = sketcher();
    let sketch = s.cx.active_sketch.unwrap();
    assert!(s.run("sketch_cam"));
    s.set_field_text("f_cam_table", "0\t0\n120\t20\n180\t20\n300\t0");
    let flat = FieldValue::Choice {
        options: &[],
        selected: 1,
    };
    s.set_field("f_cam_follower", flat);
    s.set_field("f_cam_base", FieldValue::Length(40.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(elements(&s).len(), 1);
    let cam = id_of(&s, "Cam.1");
    assert!(s.run("exit_sketch"));
    s.click(sketch, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = id_of(&s, "Pad.1");
    let volume = |s: &crate::session::Session| s.cx.build.shape(pad).unwrap().mesh.volume();
    let before = volume(&s);

    s.activate(cam);
    assert_eq!(s.active_id(), Some("sketch_cam"));
    s.set_field("f_cam_base", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, Some("err_cam_sharp"));
    s.error = None;
    s.set_field("f_cam_base", FieldValue::Length(50.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let grown = (volume(&s) - before) / 10.0;
    let want = (900.0 + 200.0) * std::f64::consts::PI;
    assert!((grown - want).abs() < 0.005 * want, "{grown} for {want}");
    // Opened again it is the same.
    let mut opened = crate::session::Session::new();
    assert!(opened.opened(&s.document_text(), None));
    assert!((volume(&opened) - volume(&s)).abs() < 1e-6 * before);
}
