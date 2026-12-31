// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch, pad, edit, undo and delete.

use super::*;

#[test]
fn sketch_then_pad_creates_a_solid() {
    let mut s = Session::new();
    sketch_rectangle(&mut s);

    // Selection -> command: Pad picks up the selected sketch.
    assert!(s.run("pad"));
    let fields = s.dialog().expect("pad opens its dialog");
    let sketch = id_of(&s, "Sketch.1");
    assert!(fields.contains(&Field {
        key: "f_profile",
        value: FieldValue::Slot {
            filled: Some(crate::command::Pick::Feature(sketch)),
            active: true
        }
    }));
    assert!(s.preview.is_some());
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();

    assert_eq!(s.active_id(), None);
    assert!(s.cx.build.errors.is_empty());
    let shape = &s.cx.build.shapes[0];
    assert_eq!(shape.feature, id_of(&s, "PartBody"));
    assert_eq!(
        s.cx.build.shape(id_of(&s, "Pad.1")).unwrap().feature,
        shape.feature
    );
    assert_eq!(shape.solid.faces.len(), 6);
    assert!((shape.mesh.volume() - 40.0 * 20.0 * 10.0).abs() < 1e-6);
    assert!(
        s.cx.doc.feature(sketch).unwrap().hidden,
        "consumed sketch is hidden"
    );

    let rows: Vec<_> =
        s.cx.doc
            .tree()
            .iter()
            .map(|&(id, d)| (s.cx.doc.feature(id).unwrap().name.clone(), d))
            .collect();
    assert_eq!(
        &rows[3..],
        [
            ("PartBody".into(), 1),
            ("Pad.1".into(), 2),
            ("Sketch.1".into(), 3)
        ]
    );
}

#[test]
fn pad_started_first_asks_for_a_profile_and_rejects_planes() {
    let mut s = Session::new();
    sketch_rectangle(&mut s);
    s.click_empty();
    assert!(s.run("pad"));
    assert_eq!(s.prompt(), "Select a sketch as the profile");
    s.ok();
    assert_eq!(s.error, Some("err_no_profile"));

    s.click(id_of(&s, "zx plane"), false);
    assert_eq!(
        s.prompt(),
        "Select a sketch as the profile",
        "a plane is not a profile"
    );
    s.click(id_of(&s, "Sketch.1"), false);
    s.ok();
    assert_eq!(s.cx.build.shapes.len(), 1);
}

#[test]
fn open_profile_is_refused_and_the_dialog_stays_open() {
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "yz plane"), false);
    s.run("line");
    s.point(v(0.0, 0.0), 0.5);
    s.point(v(10.0, 0.0), 0.5);
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    // One open line with no material to close it.
    assert_eq!(s.error, Some("err_open_profile_no_material"));
    assert_eq!(s.active_id(), Some("pad"));
    s.cancel();
    assert!(s.cx.build.shapes.is_empty());
}

#[test]
fn lines_snapped_end_to_end_close_a_profile() {
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "xy plane"), false);
    for (a, b) in [
        ((0.0, 0.0), (30.0, 0.0)),
        ((30.1, 0.2), (15.0, 20.0)),
        ((14.8, 19.9), (0.2, -0.1)),
    ] {
        s.run("line");
        s.point(v(a.0, a.1), 0.5);
        s.point(v(b.0, b.1), 0.5);
    }
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    assert!((s.cx.build.shapes[0].mesh.volume() - 30.0 * 20.0 / 2.0 * 20.0).abs() < 1e-6);
}

#[test]
fn double_click_edits_and_undo_redo_follow() {
    let mut s = padded();
    let pad = id_of(&s, "Pad.1");

    s.activate(pad);
    assert_eq!(s.active_id(), Some("pad"));
    assert_eq!(s.editing(), Some(pad));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.editing(), None);
    assert_eq!(
        s.cx.build.shapes.len(),
        1,
        "editing must not create a second pad"
    );
    assert!((s.cx.build.shapes[0].mesh.volume() - 800.0 * 10.0).abs() < 1e-6);

    assert!(s.run("undo"));
    assert!((s.cx.build.shapes[0].mesh.volume() - 800.0 * 20.0).abs() < 1e-6);
    assert!(s.run("redo"));
    assert!((s.cx.build.shapes[0].mesh.volume() - 800.0 * 10.0).abs() < 1e-6);

    s.activate(id_of(&s, "Sketch.1"));
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    s.run("circle");
    s.point(v(20.0, 10.0), 0.5);
    s.point(v(25.0, 10.0), 0.5);
    s.run("exit_sketch");
    assert_eq!(
        s.cx.build.shapes[0].solid.euler(),
        0,
        "the pad now has a through hole"
    );
}

#[test]
fn undoing_the_sketch_creation_leaves_the_sketcher() {
    let mut s = Session::new();
    s.run("sketch");
    s.click(id_of(&s, "xy plane"), false);
    assert!(s.run("undo"));
    assert_eq!(s.cx.workbench, WorkbenchId::PartDesign);
    assert_eq!(s.cx.active_sketch, None);
    assert!(!s.enabled("line"));
}

#[test]
fn delete_removes_dependents_but_not_origin_elements() {
    let mut s = padded();
    s.click(id_of(&s, "xy plane"), false);
    assert!(!s.enabled("delete"));
    s.click(id_of(&s, "Sketch.1"), false);
    assert!(s.run("delete"));
    // The pad depends on it: the Delete dialog, "Delete all children" on.
    assert_eq!(s.active_id(), Some("delete"));
    s.ok();
    assert_eq!(s.cx.doc.state.features.len(), 4);
    assert!(s.cx.build.shapes.is_empty());
}

#[test]
fn sketch_elements_are_selected_and_deleted_in_the_sketcher() {
    let mut s = padded();
    let sketch = id_of(&s, "Sketch.1");
    s.activate(sketch);
    s.run("circle");
    s.point(v(20.0, 10.0), 0.5);
    s.point(v(25.0, 10.0), 0.5);
    let ids: Vec<ElementId> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .map(|e| e.id)
            .collect();
    assert_eq!(ids.len(), 5);
    assert!(!s.enabled("delete"), "nothing selected yet");

    // While a command is running, clicks are not selections.
    s.run("line");
    s.click_element(ids[4], false);
    assert!(s.cx.selection.is_empty());
    s.cancel();

    s.click_element(ids[4], false);
    assert_eq!(s.cx.selected_elements(sketch), vec![ids[4]]);
    assert!(s.run("delete"));
    assert_eq!(s.cx.doc.sketch(sketch).unwrap().elements.len(), 4);
    assert!(s.cx.selection.is_empty());

    // Deleting two sides opens the profile: the pad reports an error, nothing is lost.
    s.click_element(ids[0], false);
    s.click_element(ids[2], true);
    assert!(s.run("delete"));
    let left: Vec<ElementId> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .map(|e| e.id)
            .collect();
    assert_eq!(
        left,
        vec![ids[1], ids[3]],
        "the other elements keep their ids"
    );
    s.run("exit_sketch");
    assert_eq!(s.cx.build.errors.len(), 1);
    assert!(s.run("undo"));
    assert!(s.cx.build.errors.is_empty());
    assert!(
        s.cx.selection
            .iter()
            .all(|i| matches!(i, SelItem::Feature(_))),
        "element selections do not outlive the sketcher"
    );
}
