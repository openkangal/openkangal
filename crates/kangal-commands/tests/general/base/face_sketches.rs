// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketches on faces that follow, move or disappear.

use super::*;

/// Lowest and highest z of the faces a feature made in its body's solid.
fn z_range(s: &Session, feature: FeatureId) -> (f64, f64) {
    let shape = s.cx.build.shape(feature).unwrap();
    shape
        .faces_of(feature)
        .into_iter()
        .flat_map(|f| shape.solid.faces[f].loops.iter().flatten())
        .flat_map(|ce| {
            let e = &shape.solid.edges[ce.edge];
            [shape.solid.vertices[e.start], shape.solid.vertices[e.end]]
        })
        .fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            (lo.min(p.z), hi.max(p.z))
        })
}

fn set_pad_length(s: &mut Session, pad: FeatureId, length: f64) {
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
}

/// Pad.1 (40 x 20 x 20 on xy), then Sketch.2 on its top face with a
/// 10 x 10 square, padded 10 mm as Pad.2.
fn pad_on_top_face() -> Session {
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");
    let top = face(&s, pad, Role::EndCap, None);
    s.click_empty();
    assert!(s.run("sketch"));
    assert_eq!(s.prompt(), "Select a plane or a planar face");
    s.click_sub(pad, SubRef::Face(top), false);
    assert_eq!(
        s.cx.workbench,
        WorkbenchId::Sketcher,
        "a planar face is a support"
    );
    let sketch = s.cx.active_sketch.unwrap();
    let plane = s.cx.sketch_plane(sketch).unwrap();
    assert!(plane.origin.z == 20.0 && plane.normal().abs_diff_eq(glam::DVec3::Z, 1e-12));
    s.run("rectangle");
    s.point(v(5.0, 5.0), 0.0);
    s.point(v(15.0, 15.0), 0.0);
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(z_range(&s, id_of(&s, "Pad.2")), (20.0, 30.0));
    s
}

#[test]
fn a_sketch_on_a_face_follows_the_face() {
    let mut s = pad_on_top_face();
    let pad1 = id_of(&s, "Pad.1");
    let pad2 = id_of(&s, "Pad.2");
    let sketch = id_of(&s, "Sketch.2");
    assert_eq!(s.cx.doc.users_of(pad1), vec![sketch]);

    set_pad_length(&mut s, pad1, 35.0);
    assert_eq!(z_range(&s, pad1), (0.0, 35.0));
    assert_eq!(z_range(&s, pad2), (35.0, 45.0), "Pad.2 moved with the face");
    assert!(s.cx.build.errors.is_empty());

    // Reversed, the top face is the start cap's opposite: z = 0 .. -35.
    s.activate(pad1);
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(z_range(&s, pad2), (-45.0, -35.0), "still on the end cap");

    // Undo brings everything back.
    s.run("undo");
    s.run("undo");
    assert_eq!(z_range(&s, pad2), (20.0, 30.0));

    // Unrelated elements added to Sketch.1 (a hole, then a separate island)
    // change the number of faces of Pad.1; the sketch keeps its face.
    let sketch1 = id_of(&s, "Sketch.1");
    for (center, radius) in [(v(30.0, 10.0), 3.0), (v(80.0, 10.0), 5.0)] {
        s.cx.doc.checkpoint();
        s.cx.doc
            .sketch_mut(sketch1)
            .unwrap()
            .add(SketchEntity::Circle { center, radius });
        s.refresh();
        assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
        assert_eq!(z_range(&s, pad2), (20.0, 30.0));
    }
    assert_eq!(s.cx.build.shape(pad1).unwrap().faces_of(pad1).len(), 10);
}

#[test]
fn a_planar_side_face_is_a_support_too() {
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");
    // Element 2 is the right side of the rectangle (x = 40).
    let right = face(&s, pad, Role::Side, Some(2));
    // Selection -> command: the face is picked up when Sketch starts.
    s.click_sub(pad, SubRef::Face(right), false);
    assert!(s.run("sketch"));
    let sketch = s.cx.active_sketch.expect("the selected face was used");
    let plane = s.cx.sketch_plane(sketch).unwrap();
    assert!(plane.normal().abs_diff_eq(glam::DVec3::X, 1e-12));
    assert_eq!(plane.origin.x, 40.0);
    assert!(s.run("normal_view"));
    assert_eq!(s.cx.last_view_request(), Some(ViewRequest::NormalTo(plane)));
}

#[test]
fn a_cylindrical_face_is_not_a_support() {
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "xy plane"), false);
    s.run("circle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(10.0, 0.0), 0.0);
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    let pad = id_of(&s, "Pad.1");
    let side = face(&s, pad, Role::Side, None);
    s.click_empty();
    s.run("sketch");
    s.click_sub(pad, SubRef::Face(side), false);
    assert_eq!(s.active_id(), Some("sketch"), "still waiting for a plane");
    assert_eq!(s.cx.workbench, WorkbenchId::PartDesign);
}

#[test]
fn with_pad_running_a_face_click_gives_the_profile() {
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    s.run("pad");
    s.click_sub(pad, SubRef::Face(0), false);
    assert_eq!(s.active_id(), Some("pad"));
    let row = s.dialog_row("f_profile").unwrap();
    assert!(
        matches!(
            row.value,
            FieldValue::Slot {
                filled: Some(_),
                ..
            }
        ),
        "{row:?}"
    );
}

#[test]
fn a_support_face_that_disappears_fails_cleanly() {
    let mut s = padded();
    let pad1 = id_of(&s, "Pad.1");
    let sketch1 = id_of(&s, "Sketch.1");
    let right = face(&s, pad1, Role::Side, Some(2));
    s.click_sub(pad1, SubRef::Face(right), false);
    s.run("sketch");
    s.run("circle");
    s.point(v(10.0, 10.0), 0.0);
    s.point(v(14.0, 10.0), 0.0);
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    let (sketch2, pad2) = (id_of(&s, "Sketch.2"), id_of(&s, "Pad.2"));
    assert!(s.cx.build.shape(pad2).is_some());

    // Replace the right side of the rectangle by a new element.
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(sketch1).unwrap();
    sk.remove(ElementId(2));
    sk.add(SketchEntity::Line {
        a: v(40.0, 0.0),
        b: v(40.0, 20.0),
    });
    s.refresh();
    assert!(s.cx.build.shape(pad1).is_some());
    assert!(s.cx.build.shape(pad2).is_none());
    assert!(s.cx.build.errors.contains(&(sketch2, "err_ref_missing")));
    // The update stops at the sketch: the pad is not updated.
    assert_eq!(s.cx.build.error(pad2), None);
    assert!(s.cx.build.not_updated.contains(&pad2));
    // The sketch cannot be opened without its plane, and nothing panics.
    s.activate(sketch2);
    assert_eq!(s.cx.workbench, WorkbenchId::PartDesign);
    s.run("undo");
    assert!(s.cx.build.errors.is_empty());
}

#[test]
fn a_pad_cannot_use_a_sketch_on_its_own_face() {
    let mut s = pad_on_top_face();
    let pad1 = id_of(&s, "Pad.1");
    let sketch2 = id_of(&s, "Sketch.2");
    s.activate(pad1);
    s.set_field(
        "f_profile",
        FieldValue::Slot {
            filled: Some(crate::command::Pick::Feature(sketch2)),
            active: true,
        },
    );
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_ref_later"));
    assert_eq!(s.active_id(), Some("pad"), "the dialog stays open");
}

#[test]
fn a_sketch_on_a_face_is_saved_and_opened() {
    let s = pad_on_top_face();
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    let pad2 = id_of(&t, "Pad.2");
    assert_eq!(z_range(&t, pad2), (20.0, 30.0));
}
