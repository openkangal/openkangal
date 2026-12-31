// SPDX-License-Identifier: AGPL-3.0-or-later
//! The arrows of a dialog in the view (docs/design/grips.md): pulled with
//! the ray through the cursor, or moved by a script.

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind};
use crate::grip::{Grip, Pointer};
use crate::session::{GripTo, Session, ShownGrip};
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Ray;

/// Away from the arrows, above and beside the part.
const EYE: DVec3 = DVec3::new(200.0, -300.0, 150.0);

/// A 40 x 20 rectangle on the xy plane, and the Pad dialog open on it.
fn open_pad(s: &mut Session, corner: DVec2) {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let at = |x: f64, y: f64| corner + DVec2::new(x, y);
    let p = [at(0.0, 0.0), at(40.0, 0.0), at(40.0, 20.0), at(0.0, 20.0)];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
}

fn grip(s: &Session, field: &str) -> ShownGrip {
    let all = s.grips();
    let names: Vec<&str> = all.iter().map(|g| g.grip.field).collect();
    let found = all.iter().find(|g| g.grip.field == field);
    found
        .unwrap_or_else(|| panic!("{field} in {names:?}"))
        .clone()
}

/// The cursor over the place where the grip would stand at `value`, a pixel
/// being a tenth of a millimetre.
fn over(g: &Grip, value: f64) -> Pointer {
    Pointer {
        ray: Ray {
            origin: EYE,
            dir: (g.head(value) - EYE).normalize(),
        },
        perspective: true,
        pixel: 0.1,
        up: 0.0,
        fine: false,
    }
}

fn pull(s: &mut Session, field: &str, by_way_of: &[f64]) {
    let g = grip(s, field);
    assert!(s.grip_start(field, &over(&g.grip, g.value)));
    for v in by_way_of {
        s.grip_move(&over(&g.grip, *v));
    }
}

fn length(s: &Session, field: &str) -> f64 {
    let rows = s.dialog().expect("a dialog");
    match rows.iter().find(|r| r.key == field).map(|r| r.value) {
        Some(FieldValue::Length(v) | FieldValue::Angle(v)) => v,
        other => panic!("{field}: {other:?}"),
    }
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

#[test]
fn a_pulled_pad_is_the_typed_one() {
    let (mut pulled, mut typed) = (Session::new(), Session::new());
    for s in [&mut pulled, &mut typed] {
        open_pad(s, DVec2::ZERO);
    }
    let g = grip(&pulled, "f_length");
    // In the middle of the rectangle, 20 mm above it.
    let head = g.grip.head(g.value);
    assert!(head.distance(DVec3::new(20.0, 10.0, 20.0)) < 1e-9, "{head}");
    let before = pulled.cx.doc.undo_depth();
    pull(&mut pulled, "f_length", &[21.3, 23.0, 25.2]);
    assert_eq!(length(&pulled, "f_length"), 25.0);
    pulled.grip_end();
    pulled.ok();
    assert_eq!(pulled.error, None);
    assert_eq!(pulled.cx.doc.undo_depth(), before + 1);
    typed.set_field("f_length", FieldValue::Length(25.0));
    typed.ok();
    assert_eq!(pulled.cx.doc.state.features, typed.cx.doc.state.features);
}

#[test]
fn escape_puts_the_value_back_and_the_dialog_stays() {
    let mut s = Session::new();
    open_pad(&mut s, DVec2::ZERO);
    pull(&mut s, "f_length", &[35.0]);
    assert_eq!(length(&s, "f_length"), 35.0);
    assert!(s.grip_cancel());
    assert_eq!(length(&s, "f_length"), 20.0);
    assert_eq!(s.active_id(), Some("pad"));
    assert!(!s.grip_cancel());
}

#[test]
fn an_arrow_catches_on_a_face_of_another_pad() {
    let mut s = Session::new();
    open_pad(&mut s, DVec2::ZERO);
    s.set_field("f_length", FieldValue::Length(24.6));
    s.ok();
    open_pad(&mut s, DVec2::new(20.0, 0.0));
    // 25.2 lies six pixels above the top of the first pad.
    pull(&mut s, "f_length", &[25.2]);
    assert!((length(&s, "f_length") - 24.6).abs() < 1e-9);
    let text = grip(&s, "f_length").text;
    assert!(text.contains("face of Pad.1"), "{text}");
    s.grip_end();
    s.ok();
    assert_eq!(s.error, None);
    // Redefined, the second pad does not catch on its own top: 24.6 is still
    // that of the first, 40 is free.
    s.activate(last(&s));
    pull(&mut s, "f_length", &[40.3]);
    assert_eq!(length(&s, "f_length"), 40.0);
}

#[test]
fn the_arrow_that_turns_the_pad_round_is_clicked() {
    let mut s = Session::new();
    open_pad(&mut s, DVec2::ZERO);
    let up = grip(&s, "f_length").grip.heading(0.0);
    s.click_grip("f_reversed");
    let down = grip(&s, "f_length").grip.heading(0.0);
    assert!(up.distance(DVec3::Z) < 1e-12 && down.distance(-DVec3::Z) < 1e-12);
}

#[test]
fn a_script_moves_an_arrow_to_a_value_or_a_place() {
    let mut s = Session::new();
    open_pad(&mut s, DVec2::ZERO);
    assert_eq!(s.move_grip("f_length", GripTo::Value(31.0)), Ok(()));
    assert_eq!(length(&s, "f_length"), 31.0);
    let place = GripTo::Point(DVec3::new(70.0, -5.0, 12.5));
    assert_eq!(s.move_grip("f_length", place), Ok(()));
    assert_eq!(length(&s, "f_length"), 12.5);
    // A row without an arrow, and a dialog without a place for one.
    assert_eq!(
        s.move_grip("f_draft", GripTo::Value(1.0)),
        Err("err_grip_none")
    );
    s.cancel();
    assert!(s.run("hole"));
    assert_eq!(
        s.move_grip("f_hole_depth", GripTo::Value(1.0)),
        Err("err_grip_none"),
        "nothing is picked yet"
    );
}

#[test]
fn the_arrow_of_a_round_stands_in_the_middle_of_its_arc() {
    let mut s = Session::new();
    open_pad(&mut s, DVec2::ZERO);
    s.ok();
    let shape = s.cx.build.shapes[0].clone();
    // The upright edge at the origin.
    let edge = shape.solid.edges.iter().position(|e| {
        let m = e.eval(0.5 * (e.t0 + e.t1));
        m.distance(DVec3::Z * 10.0) < 1e-9
    });
    let sub = crate::naming::SubRef::Edge(edge.expect("the edge"));
    assert!(s.run("edge_fillet"));
    s.click_sub(shape.feature, sub, false);
    s.set_field("f_fillet_radius", FieldValue::Length(5.0));
    let g = grip(&s, "f_fillet_radius");
    // 5 (sqrt 2 - 1) from the edge, along the diagonal.
    let off = (5.0 * (2f64.sqrt() - 1.0)) / 2f64.sqrt();
    let head = g.grip.head(g.value);
    assert!(head.distance(DVec3::new(off, off, 10.0)) < 1e-9, "{head}");
    s.move_grip("f_fillet_radius", GripTo::Value(7.0)).unwrap();
    s.ok();
    assert_eq!(s.error, None);
    let kind = &s.cx.doc.feature(last(&s)).unwrap().kind;
    assert!(matches!(kind, FeatureKind::EdgeFillet(f) if f.radius == 7.0));
}

#[test]
fn a_plane_is_pulled_off_its_reference() {
    let mut s = Session::new();
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("ref_plane"));
    s.move_grip("f_pl_offset", GripTo::Point(DVec3::new(3.0, 4.0, 17.0)))
        .unwrap();
    assert_eq!(length(&s, "f_pl_offset"), 17.0);
}
