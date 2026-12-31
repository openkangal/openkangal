// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies and boolean features, driven through the session like a user
//! (docs/design/features.md §12).

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{ChamferObject, Document, FeatureId, FeatureKind, Problem, FORMAT_VERSION};
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// The one selected feature (what OK of a feature dialog leaves).
fn selected(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A rectangle sketch on the xy plane padded from `z0` to `z1`, in the
/// in-work body. Elements 1..4: the sides y = y0, x = x1, y = y1, x = x0.
fn block(
    s: &mut Session,
    (x0, y0): (f64, f64),
    (x1, y1): (f64, f64),
    z0: f64,
    z1: f64,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(z1));
    s.set_field("f_length2", FieldValue::Length(-z0));
    s.ok();
    assert_eq!(s.error, None);
    selected(s)
}

/// PartBody: a 40 x 20 x 10 block (8000 mm3). Body.2 (in work): a block
/// x 20..60, y 5..15, z 5..15 (4000 mm3). They share x 20..40, y 5..15,
/// z 5..10 (1000 mm3).
fn two_bodies() -> (Session, FeatureId, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    let pad1 = block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    let pad2 = block(&mut s, (20.0, 5.0), (60.0, 15.0), 5.0, 15.0);
    let part = s.cx.doc.main_body().unwrap();
    (s, part, body2, pad1, pad2)
}

fn volume_of(s: &Session, body: FeatureId) -> f64 {
    s.cx.build
        .shapes
        .iter()
        .find(|sh| sh.feature == body)
        .unwrap_or_else(|| panic!("body {body:?} has no shape"))
        .mesh
        .volume()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6 * b.abs().max(1.0)
}

/// Runs `command` with the operated `body` selected, then OK.
fn operate(s: &mut Session, command: &str, body: FeatureId) -> Option<FeatureId> {
    s.click(body, false);
    assert!(s.run(command));
    s.ok();
    if s.error.is_some() {
        s.cancel();
        return None;
    }
    Some(selected(s))
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

#[test]
fn insert_body_adds_an_empty_body_in_work_and_new_features_go_into_it() {
    let mut s = Session::new();
    let pad1 = block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    let part = s.cx.doc.main_body().unwrap();
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    assert!(!s.cx.underlined(part), "one body: nothing to tell apart");
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    assert_eq!(
        s.cx.doc.in_work_body(),
        Some(body2),
        "the new body is in work"
    );
    assert!(s.cx.underlined(body2) && !s.cx.underlined(part));
    assert!(s.cx.doc.members(body2).is_empty());
    assert_eq!(s.cx.build.shapes.len(), 1, "an empty body has no solid");
    let pad2 = block(&mut s, (50.0, 0.0), (60.0, 10.0), 0.0, 5.0);
    assert_eq!(s.cx.doc.body_of(pad2), Some(body2));
    let sketch2 = id_of(&s, "Sketch.2");
    assert_eq!(s.cx.doc.body_of(sketch2), Some(body2), "sketches too");
    assert_eq!(s.cx.doc.body_of(pad1), Some(part));
    // Two standalone bodies: two solids in the view.
    assert_eq!(s.visible().solids.len(), 2);
    assert!(close(volume_of(&s, part), 8000.0));
    assert!(close(volume_of(&s, body2), 500.0));
    // Back in PartBody, a feature goes to its end, before Body.2.
    s.click(part, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    let pad3 = block(&mut s, (0.0, 30.0), (10.0, 40.0), 0.0, 5.0);
    assert_eq!(s.cx.doc.body_of(pad3), Some(part));
    assert!(s.cx.doc.index(pad3) < s.cx.doc.index(body2));
    assert!(close(volume_of(&s, part), 8500.0));
    // The tree: each body with its own features.
    let tree = s.cx.doc.tree();
    let depth = |id| tree.iter().find(|r| r.0 == id).unwrap().1;
    assert_eq!((depth(part), depth(body2)), (1, 1));
    assert_eq!((depth(pad1), depth(pad2), depth(pad3)), (2, 2, 2));
    assert_valid(&s);
}

#[test]
fn insert_body_and_define_in_work_object_are_one_undo_step_each() {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    let part = s.cx.doc.main_body().unwrap();
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    s.click(part, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
    assert!(s.run("undo"));
    assert!(!s.cx.doc.is_body(body2), "the body is gone");
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    assert!(s.run("redo"));
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
}

#[test]
fn define_in_work_object_takes_a_body_or_a_feature_of_one() {
    let (mut s, part, body2, pad1, pad2) = two_bodies();
    // The last feature of PartBody stands for PartBody.
    s.click(pad1, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.notice, None);
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    // A feature in the middle of a body: it is the In Work Object, in its
    // body.
    let sketch2 = id_of(&s, "Sketch.2");
    s.click(sketch2, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.notice, None);
    assert_eq!(s.cx.doc.in_work_feature(), Some(sketch2));
    assert_eq!(
        s.cx.doc.in_work_body(),
        s.cx.doc.body_of(sketch2),
        "the body of the feature"
    );
    s.click(pad2, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
    // Nothing selected: not available.
    s.click_empty();
    assert!(!s.enabled("define_in_work_object"));
}

#[test]
fn add_unites_the_body_into_partbody_and_moves_it_under_the_feature() {
    let (mut s, part, body2, pad1, pad2) = two_bodies();
    let add = operate(&mut s, "boolean_add", body2).expect("Add is made");
    assert_eq!(s.cx.doc.feature(add).unwrap().name, "Add.1");
    assert_eq!(s.cx.doc.body_of(add), Some(part), "into the target");
    assert_eq!(s.cx.doc.members(part).last(), Some(&add));
    assert_eq!(s.cx.build.error(add), None);
    assert_eq!(s.cx.build.shapes.len(), 1, "Body.2 is not drawn on its own");
    assert!(close(volume_of(&s, part), 11000.0), "the union");
    // The tree: Body.2 under Add.1, its features below it.
    let tree = s.cx.doc.tree();
    let depth = |id| tree.iter().find(|r| r.0 == id).unwrap().1;
    let at = |id| tree.iter().position(|r| r.0 == id).unwrap();
    assert_eq!(depth(add), 2);
    assert_eq!(depth(body2), 3);
    assert_eq!(depth(pad2), 4);
    assert!(at(pad1) < at(add) && at(add) < at(body2) && at(body2) < at(pad2));
    // Body.2's faces are shown in PartBody, and keep their names.
    let shape = s.cx.build.shape(pad2).expect("Pad.2 is shown in PartBody");
    assert_eq!(shape.feature, part);
    assert!(shape.faces.iter().any(|f| f.feature == pad2));
    assert_eq!(s.cx.build.shape(body2).map(|sh| sh.feature), Some(part));
    assert_valid(&s);
}

#[test]
fn remove_and_intersect_give_the_difference_and_the_common_part() {
    for (command, expected, name) in [
        ("boolean_remove", 7000.0, "Remove.1"),
        ("boolean_intersect", 1000.0, "Intersect.1"),
        ("boolean_assemble", 11000.0, "Assemble.1"),
    ] {
        let (mut s, part, body2, _, _) = two_bodies();
        let f = operate(&mut s, command, body2).expect("made");
        assert_eq!(s.cx.doc.feature(f).unwrap().name, name);
        assert_eq!(s.cx.build.error(f), None, "{command}");
        assert!(
            close(volume_of(&s, part), expected),
            "{command}: {}",
            volume_of(&s, part)
        );
        assert_valid(&s);
    }
}

#[test]
fn the_dialog_opens_empty_and_says_what_is_missing_on_ok_only() {
    let (mut s, part, body2, _, _) = two_bodies();
    s.click_empty();
    assert!(s.run("boolean_add"));
    // Nothing is an error while the dialog is open.
    let dialog = s.dialog().unwrap();
    assert!(dialog.iter().all(|f| f.key != "f_bool_state"));
    assert_eq!(
        row(&s, "f_bool_add"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    // The target shows its default: the in-work body (Body.2 here).
    assert!(matches!(
        row(&s, "f_bool_to"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == body2
    ));
    s.ok();
    assert_eq!(s.error, Some("err_bool_no_body"));
    assert_eq!(s.active_id(), Some("boolean_add"));
    // Picking Body.2 as the operated body makes the target PartBody.
    s.click(body2, false);
    assert!(matches!(
        row(&s, "f_bool_to"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == part
    ));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
}

#[test]
fn a_selected_feature_of_a_body_fills_the_operated_box() {
    let (mut s, part, body2, _, pad2) = two_bodies();
    s.click(pad2, false);
    assert!(s.run("boolean_remove"));
    assert!(matches!(
        row(&s, "f_bool_remove"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == body2
    ));
    assert!(matches!(
        row(&s, "f_bool_from"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == part
    ));
    // The preview is the operated body, drawn through the model.
    assert!(s.preview.is_some());
    assert!(s.visible().preview_through);
}

#[test]
fn the_same_body_twice_the_main_body_a_used_body_and_cycles_are_refused() {
    let (mut s, part, body2, _, _) = two_bodies();
    // The same body as operated and target.
    s.click_empty();
    assert!(s.run("boolean_add"));
    s.click(body2, false);
    s.set_field(
        "f_bool_to",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(body2, false);
    assert_eq!(
        s.field_text("f_bool_state"),
        "A body cannot be operated into itself"
    );
    s.ok();
    assert_eq!(s.error, Some("err_bool_self"));
    s.cancel();
    // The main body as the operated one.
    s.click(part, false);
    assert!(s.run("boolean_add"));
    s.set_field(
        "f_bool_to",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(body2, false);
    s.ok();
    assert_eq!(s.error, Some("err_bool_main"));
    s.cancel();
    // A body used once cannot be used again.
    assert!(operate(&mut s, "boolean_add", body2).is_some());
    s.click(body2, false);
    assert!(s.run("boolean_remove"));
    s.ok();
    assert_eq!(s.error, Some("err_bool_used"));
    s.cancel();
}

#[test]
fn a_boolean_that_would_make_a_cycle_is_refused_in_the_dialog() {
    let (mut s, part, body2, _, _) = two_bodies();
    // Body.3, then Body.3 into Body.2.
    assert!(s.run("insert_body"));
    let body3 = id_of(&s, "Body.3");
    block(&mut s, (0.0, 0.0), (5.0, 5.0), 0.0, 30.0);
    s.click_empty();
    assert!(s.run("boolean_add"));
    s.click(body3, false);
    s.set_field(
        "f_bool_to",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(body2, false);
    s.ok();
    assert_eq!(s.error, None);
    // Body.2 into Body.3 now: Body.3 is inside Body.2.
    s.click_empty();
    assert!(s.run("boolean_add"));
    s.click(body2, false);
    s.set_field(
        "f_bool_to",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(body3, false);
    assert_eq!(
        s.field_text("f_bool_state"),
        "The target body depends on the operated body: the operation would make a cycle"
    );
    s.ok();
    assert_eq!(s.error, Some("err_bool_cycle"));
    s.cancel();
    let _ = part;
    assert!(s.cx.doc.check().is_ok());
}

#[test]
fn each_ok_is_one_undo_step_and_redo_brings_it_back() {
    let (mut s, part, body2, _, _) = two_bodies();
    let before = s.cx.doc.state.clone();
    let add = operate(&mut s, "boolean_add", body2).unwrap();
    assert!(close(volume_of(&s, part), 11000.0));
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state, before);
    assert_eq!(s.cx.build.shapes.len(), 2);
    assert!(s.run("redo"));
    assert!(s.cx.doc.feature(add).is_some());
    assert!(close(volume_of(&s, part), 11000.0));
}

#[test]
fn double_click_redefines_a_boolean_and_a_new_target_moves_it() {
    let (mut s, part, body2, _, _) = two_bodies();
    assert!(s.run("insert_body"));
    let body3 = id_of(&s, "Body.3");
    block(&mut s, (100.0, 0.0), (110.0, 10.0), 0.0, 10.0);
    let add = operate(&mut s, "boolean_add", body2).unwrap();
    // Into PartBody: the in-work Body.3 is not the operated body, so it is
    // the default target. Check where it went.
    assert_eq!(s.cx.doc.body_of(add), Some(body3));
    // Redefine: target PartBody.
    s.activate(add);
    assert_eq!(s.active_id(), Some("boolean_add"));
    assert!(matches!(
        row(&s, "f_bool_add"),
        FieldValue::Slot { filled: Some(Pick::Feature(b)), .. } if b == body2
    ));
    s.set_field(
        "f_bool_to",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(part, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.body_of(add), Some(part), "moved to PartBody's end");
    assert_eq!(s.cx.doc.members(part).last(), Some(&add));
    assert!(close(volume_of(&s, part), 11000.0));
    assert!(close(volume_of(&s, body3), 1000.0));
    assert_eq!(s.cx.doc.feature(add).unwrap().name, "Add.1");
}

#[test]
fn deleting_a_boolean_gives_the_body_back_and_deleting_a_body_takes_its_features() {
    let (mut s, part, body2, _, pad2) = two_bodies();
    let add = operate(&mut s, "boolean_add", body2).unwrap();
    assert!(s.cx.doc.deletable(add));
    s.click(add, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(add).is_none());
    assert!(s.cx.doc.is_body(body2), "the body stays");
    assert_eq!(s.cx.build.shapes.len(), 2, "standalone again");
    assert!(close(volume_of(&s, body2), 4000.0));
    // The main body cannot be deleted; Body.2 can, with its features.
    assert!(!s.cx.doc.deletable(part));
    let sketch2 = id_of(&s, "Sketch.2");
    s.click(body2, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"));
    s.ok();
    for id in [body2, pad2, sketch2] {
        assert!(s.cx.doc.feature(id).is_none());
    }
    assert_eq!(s.cx.doc.in_work_body(), Some(part), "in work falls back");
    assert_eq!(s.cx.build.shapes.len(), 1);
    assert!(s.cx.doc.check().is_ok());
    // Deleting an operated body deletes the boolean with it.
    let (mut s, part, body2, _, _) = two_bodies();
    let add = operate(&mut s, "boolean_add", body2).unwrap();
    s.click(body2, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"));
    s.ok();
    assert!(s.cx.doc.feature(add).is_none());
    assert!(close(volume_of(&s, part), 8000.0));
}

#[test]
fn hiding_a_body_hides_its_solid() {
    let (mut s, part, body2, _, pad2) = two_bodies();
    s.click(body2, false);
    assert!(s.run("hide_show"));
    let visible: Vec<FeatureId> = s.visible().solids.iter().map(|sh| sh.feature).collect();
    assert_eq!(visible, vec![part]);
    // Hide / Show on a feature acts on its body.
    s.click(pad2, false);
    assert!(s.run("hide_show"));
    assert_eq!(s.visible().solids.len(), 2);
}

#[test]
fn save_then_open_keeps_the_bodies_tree_in_work_object_and_volumes() {
    let (mut s, part, body2, _, _) = two_bodies();
    assert!(s.run("insert_body"));
    let body3 = id_of(&s, "Body.3");
    block(&mut s, (100.0, 0.0), (110.0, 10.0), 0.0, 10.0);
    s.click(body2, false);
    assert!(s.run("boolean_remove"));
    s.set_field(
        "f_bool_from",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(part, false);
    s.ok();
    assert_eq!(s.error, None);
    // Remove.1 in PartBody is in work now; Body.3 is put back in work so the
    // file names it.
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    s.click(body3, false);
    assert!(s.run("define_in_work_object"));
    let text = s.document_text();
    assert!(text.contains(&format!("\"version\": {FORMAT_VERSION}")));
    assert!(text.contains("\"in_work\""));
    let doc = Document::from_json(&text).expect("it opens");
    let mut t = Session::new();
    t.load(doc);
    assert_eq!(t.cx.doc.tree(), s.cx.doc.tree());
    assert_eq!(t.cx.doc.in_work_body(), Some(body3));
    assert!(close(volume_of(&t, part), 7000.0));
    assert!(close(volume_of(&t, body3), 1000.0));
}

#[test]
fn a_file_whose_bodies_do_not_hold_together_is_refused() {
    let (mut s, _, body2, _, _) = two_bodies();
    operate(&mut s, "boolean_add", body2).unwrap();
    let text = s.document_text();
    let mut file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let features = file["document"]["features"].as_array_mut().unwrap();
    // A second boolean on Body.2.
    let mut copy = features
        .iter()
        .find(|f| f["name"] == "Add.1")
        .unwrap()
        .clone();
    copy["id"] = 999.into();
    copy["name"] = "Add.9".into();
    features.push(copy);
    file["document"]["next_id"] = 1000.into();
    let err = Document::read(&file.to_string()).unwrap_err();
    assert_eq!(err.problem, Some(Problem::OperatedTwice(body2.0)));
    // A boolean on the main body.
    let mut file: serde_json::Value = serde_json::from_str(&text).unwrap();
    for f in file["document"]["features"].as_array_mut().unwrap() {
        if f["name"] == "Add.1" {
            f["kind"]["Add"]["body"] = 4.into();
        }
    }
    let err = Document::read(&file.to_string()).unwrap_err();
    assert!(matches!(err.problem, Some(Problem::BadOperand { .. })));
    // A sketch before every body.
    let mut file: serde_json::Value = serde_json::from_str(&text).unwrap();
    let features = file["document"]["features"].as_array_mut().unwrap();
    let sketch = features.remove(4);
    features.insert(1, sketch);
    let err = Document::read(&file.to_string()).unwrap_err();
    assert!(matches!(err.problem, Some(Problem::OutsideBody(_))));
}

/// A pocket of r 3 and depth 4 into the 40 x 20 x 10 block, made as the first
/// feature of a new body: it begins a body of negative material.
fn negative_body() -> (Session, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    let part = s.cx.doc.main_body().unwrap();
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: v(10.0, 10.0),
            radius: 3.0,
        });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(4.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None, "a pocket may begin a body");
    let pocket = selected(&s);
    (s, part, body2, pocket)
}

#[test]
fn a_pocket_begins_a_body_of_negative_material() {
    let (mut s, part, body2, pocket) = negative_body();
    let cavity = std::f64::consts::PI * 9.0 * 4.0;
    // The view's mesh of a circle: one percent of the volume.
    let near = |a: f64, b: f64| (a - b).abs() < 0.01 * b;
    assert_eq!(s.cx.build.error(pocket), None);
    assert!(near(volume_of(&s, body2), cavity), "the removed material");
    assert!(near(volume_of(&s, part), 8000.0));
    // Assemble and Remove take it out of PartBody (as recorded in
    // k3_body_pocket_assembled, k3_body_pocket_removed); Add leaves
    // PartBody as it is (k3_body_pocket_added).
    for (command, expected) in [
        ("boolean_assemble", 8000.0 - cavity),
        ("boolean_remove", 8000.0 - cavity),
        ("boolean_add", 8000.0),
    ] {
        let (mut s, part, body2, _) = negative_body();
        let f = operate(&mut s, command, body2).expect("made");
        // Add changes nothing here, and says so.
        let told = (command == "boolean_add").then_some("warn_adds_removed_body");
        assert_eq!(s.cx.build.error(f), told, "{command}");
        assert!(
            near(volume_of(&s, part), expected),
            "{command}: {}",
            volume_of(&s, part)
        );
        assert_valid(&s);
    }
    // A second pocket in the body adds to the removed material; a pad cuts
    // it (k3_body_two_pockets_assembled, k3_body_pocket_then_pad_assembled).
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: v(10.0, 10.0),
            radius: 3.0,
        });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(
        near(volume_of(&s, body2), cavity / 2.0),
        "the pad cut the removed material: {}",
        volume_of(&s, body2)
    );
}

#[test]
fn a_body_sketched_on_a_face_of_partbody_updates_before_the_add() {
    let mut s = Session::new();
    let pad1 = block(&mut s, (0.0, 0.0), (40.0, 20.0), 0.0, 10.0);
    let part = s.cx.doc.main_body().unwrap();
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    // A sketch on PartBody's top face, in Body.2.
    let top = FaceName {
        feature: pad1,
        role: Role::EndCap,
        element: ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    };
    s.click_empty();
    assert!(s.run("sketch"));
    let shape = s.cx.build.shape(pad1).unwrap();
    let sub = shape.resolve(&SubName::Face(top)).unwrap();
    s.click_sub(part, sub, false);
    let sketch = s.cx.active_sketch.expect("the face was taken");
    assert_eq!(s.cx.doc.body_of(sketch), Some(body2));
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: v(10.0, 10.0),
            radius: 4.0,
        });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    // Then PartBody changes after Body.2's sketch in the list... and Body.2
    // is added to PartBody: Body.2 comes before Add.1 in the update.
    let add = operate(&mut s, "boolean_add", body2).unwrap();
    let (order, cyclic) = s.cx.doc.update_order();
    assert!(cyclic.is_empty());
    let at = |id| order.iter().position(|&x| x == id).unwrap();
    assert!(at(sketch) > at(pad1) && at(body2) < at(add));
    let expected = 8000.0 + std::f64::consts::PI * 16.0 * 5.0;
    let got = volume_of(&s, part);
    assert!(
        (got - expected).abs() < 0.01 * expected,
        "{got} vs {expected}"
    );
    assert_eq!(s.cx.build.errors, vec![]);
}

/// The face of `feature` with `role` and `element`.
fn face(feature: FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

#[test]
fn a_chamfer_on_an_edge_between_two_bodies_survives_a_rebuild() {
    let (mut s, part, body2, pad1, pad2) = two_bodies();
    operate(&mut s, "boolean_add", body2).unwrap();
    // PartBody is in work again to dress up the result.
    s.click(part, false);
    assert!(s.run("define_in_work_object"));
    // The concave edge where PartBody's top (z = 10) meets Body.2's side
    // y = 5 (element 1 of Pad.2's sketch).
    let mut faces = vec![face(pad1, Role::EndCap, 1), face(pad2, Role::Side, 1)];
    faces.sort();
    let edge = SubName::Edge(faces.clone().into());
    let shape = s.cx.build.shape(part).unwrap();
    let sub = shape.resolve(&edge).expect("the edge exists in the union");
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    s.click_sub(part, sub, false);
    s.ok();
    assert_eq!(s.error, None);
    let chamfer = selected(&s);
    assert_eq!(s.cx.doc.body_of(chamfer), Some(part));
    match &s.cx.doc.feature(chamfer).unwrap().kind {
        FeatureKind::Chamfer(c) => assert_eq!(c.objects, vec![ChamferObject::Edge(faces.into())]),
        k => panic!("{k:?}"),
    }
    assert_eq!(s.cx.build.error(chamfer), None);
    let v1 = volume_of(&s, part);
    // Body.2's pad gets taller: the edge is still there, the chamfer too.
    s.activate(pad2);
    s.set_field("f_length", FieldValue::Length(18.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(
        s.cx.build.error(chamfer),
        None,
        "the chamfer still resolves"
    );
    let v2 = volume_of(&s, part);
    assert!(close(v2 - v1, 40.0 * 10.0 * 3.0), "{v1} -> {v2}");
    assert_valid(&s);
}

#[test]
fn a_dress_up_does_not_take_a_face_of_another_body() {
    let (mut s, part, body2, _, pad2) = two_bodies();
    // Body.2 is in work: an edge of PartBody is refused with a reason.
    let shape = s.cx.build.shape(part).unwrap();
    let edge = shape.name_of(crate::naming::SubRef::Edge(0));
    let sub = shape.resolve(&edge).unwrap();
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.click_sub(part, sub, false);
    assert_eq!(
        row(&s, "f_fillet_objects"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    assert!(s.field_text("f_fillet_state").contains("another body"));
    // An edge of Body.2 is taken.
    let shape = s.cx.build.shape(pad2).unwrap();
    let sub = shape
        .resolve(&shape.name_of(crate::naming::SubRef::Edge(0)))
        .unwrap();
    s.click_sub(body2, sub, false);
    assert!(matches!(
        row(&s, "f_fillet_objects"),
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    ));
}

/// The edge between two faces, as the result of `body` shows it.
fn edge_of(s: &Session, body: FeatureId, a: FaceName, b: FaceName) -> crate::naming::SubRef {
    let mut faces = vec![a, b];
    faces.sort();
    let shape = s.cx.build.shape(body).unwrap();
    shape
        .resolve(&SubName::Edge(faces.into()))
        .expect("the edge exists in the result")
}

#[test]
fn a_boolean_puts_its_result_in_work_and_undo_gives_the_body_back() {
    // Body.2 is in work when Intersect consumes it; the boolean is made in
    // PartBody, which makes it the In Work Object, so a fillet on the result goes after it.
    let (mut s, part, body2, pad1, _) = two_bodies();
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
    let intersect = operate(&mut s, "boolean_intersect", body2).unwrap();
    assert_eq!(s.cx.doc.body_of(intersect), Some(part));
    assert_eq!(s.cx.doc.in_work_body(), Some(part), "the result is in work");
    assert_eq!(s.cx.doc.in_work_object(), Some(part));
    assert!(s.cx.underlined(part) && !s.cx.underlined(body2));
    assert!(close(volume_of(&s, part), 1000.0));
    // The common block x 20..40, y 5..15, z 5..10: fillet R1 on its edge
    // x = 40, z = 10, made by PartBody's Pad.1 alone.
    let sub = edge_of(
        &s,
        part,
        face(pad1, Role::Side, 2),
        face(pad1, Role::EndCap, 1),
    );
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    s.click_sub(part, sub, false);
    assert!(!s.field_text("f_fillet_state").contains("consumed"));
    s.ok();
    assert_eq!(s.error, None);
    let fillet = selected(&s);
    assert_eq!(s.cx.doc.body_of(fillet), Some(part));
    assert_eq!(s.cx.doc.members(part).last(), Some(&fillet));
    assert_eq!(s.cx.build.error(fillet), None);
    // The shown mesh approximates the round: within 2 % of the removed
    // volume.
    let removed = (1.0 - std::f64::consts::PI / 4.0) * 10.0;
    let v = volume_of(&s, part);
    assert!((1000.0 - v - removed).abs() < 0.02 * removed, "{v}");
    assert_valid(&s);
    // Undo the fillet, then the Intersect: Body.2 is in work again.
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(intersect).is_none());
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
    assert!(s.run("redo"));
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
}

#[test]
fn a_boolean_made_while_another_body_is_in_work_puts_its_target_in_work() {
    // Body.3 in work; Add of Body.2 into PartBody (chosen in the To box):
    // PartBody's Add.1 is in work afterwards.
    let (mut s, part, body2, _, _) = two_bodies();
    assert!(s.run("insert_body"));
    let body3 = id_of(&s, "Body.3");
    block(&mut s, (100.0, 0.0), (110.0, 10.0), 0.0, 10.0);
    s.click(body2, false);
    assert!(s.run("boolean_add"));
    s.set_field(
        "f_bool_to",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(part, false);
    s.ok();
    assert_eq!(s.error, None);
    let add = selected(&s);
    assert_eq!(s.cx.doc.body_of(add), Some(part));
    assert_eq!(s.cx.doc.in_work_body(), Some(part));
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.in_work_body(), Some(body3));
    // Redefining a boolean leaves the In Work Object where it is.
    assert!(s.run("redo"));
    s.click(body3, false);
    assert!(s.run("define_in_work_object"));
    s.activate(add);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.in_work_body(), Some(body3));
}

#[test]
fn a_consumed_body_in_work_refuses_result_edges_with_a_reason() {
    // Define In Work Object on Body.2 after Intersect.1 consumed it is
    // allowed (the body is edited before the boolean). An edge only the
    // result has is refused naming the body and the boolean, instead of a
    // lost reference after OK; an edge of Body.2's own pad is taken.
    let (mut s, part, body2, pad1, pad2) = two_bodies();
    let intersect = operate(&mut s, "boolean_intersect", body2).unwrap();
    s.click(body2, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.notice, None);
    assert_eq!(s.cx.doc.in_work_body(), Some(body2));
    let result_edge = edge_of(
        &s,
        part,
        face(pad1, Role::Side, 2),
        face(pad1, Role::EndCap, 1),
    );
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    s.click_sub(part, result_edge, false);
    assert_eq!(
        row(&s, "f_fillet_objects"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    let note = s.field_text("f_fillet_state");
    assert!(
        note.contains("consumed by a boolean") && note.contains("Body.2, consumed by Intersect.1"),
        "{note}"
    );
    // The edge x = 20, y = 5 of Body.2's own pad is in the result and in
    // Body.2: taken, and the fillet goes into Body.2.
    let own_edge = edge_of(
        &s,
        part,
        face(pad2, Role::Side, 1),
        face(pad2, Role::Side, 4),
    );
    s.click_sub(part, own_edge, false);
    assert!(!s.field_text("f_fillet_state").contains("consumed"));
    s.ok();
    assert_eq!(s.error, None);
    let fillet = selected(&s);
    assert_eq!(s.cx.doc.body_of(fillet), Some(body2));
    assert_eq!(s.cx.build.error(fillet), None);
    assert_eq!(s.cx.build.error(intersect), None);
    // The rounded edge runs z 5..10 inside the common part.
    // The shown mesh approximates the round: within 2 % of the removed
    // volume.
    let removed = (1.0 - std::f64::consts::PI / 4.0) * 5.0;
    let v = volume_of(&s, part);
    assert!((1000.0 - v - removed).abs() < 0.02 * removed, "{v}");
    assert_valid(&s);
}
