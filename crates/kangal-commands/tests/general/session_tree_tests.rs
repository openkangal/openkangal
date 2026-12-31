// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree operations (docs/design/features.md §15): In Work
//! Object on a feature, Reorder, Deactivate / Activate, Delete with dependents,
//! Cut / Copy / Paste, Parents/Children, Rename and the journal.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::journal::{Journal, Step};
use crate::session::Session;
use crate::sketch::Support;
use crate::tree_ops::BROKEN;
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

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

fn volume(s: &Session) -> f64 {
    s.cx.build.shapes.iter().map(|b| b.mesh.volume()).sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3 * b.abs().max(1.0)
}

/// The names of the features, in list order.
fn names(s: &Session) -> Vec<String> {
    s.cx.doc
        .state
        .features
        .iter()
        .map(|f| f.name.clone())
        .collect()
}

/// Where a sketch goes: the xy plane, or the top face of a solid.
#[derive(Clone, Copy)]
enum On {
    Xy,
    TopOf(FeatureId),
}

/// The face of `feature`'s solid facing +z, highest first, and the plane
/// it lies in.
fn top_face(s: &Session, feature: FeatureId) -> (FeatureId, usize, kangal_kernel::geom::Plane) {
    let shape = s.cx.build.shape(feature).expect("a solid");
    let mut best: Option<(usize, kangal_kernel::geom::Plane)> = None;
    for (i, f) in shape.solid.faces.iter().enumerate() {
        if let Some(p) = f.plane() {
            let up = p.x.cross(p.y).z > 0.99;
            if up && best.is_none_or(|b| p.origin.z > b.1.origin.z + 1e-9) {
                best = Some((i, p));
            }
        }
    }
    let (i, p) = best.expect("a face up");
    (shape.feature, i, p)
}

/// A sketch on `on` started with the tools (so the journal has it); the
/// frame that turns world x, y into sketch coordinates.
fn start_sketch(s: &mut Session, on: On) -> Box<dyn Fn(DVec2) -> DVec2> {
    s.click_empty();
    assert!(s.run("sketch"));
    let frame: Box<dyn Fn(DVec2) -> DVec2> = match on {
        On::Xy => {
            let xy = id_of(s, "xy plane");
            s.click(xy, false);
            Box::new(|p| p)
        }
        On::TopOf(feature) => {
            let (owner, face, plane) = top_face(s, feature);
            s.click_sub(owner, crate::naming::SubRef::Face(face), false);
            Box::new(move |p: DVec2| {
                let d = glam::DVec3::new(p.x, p.y, plane.origin.z) - plane.origin;
                DVec2::new(d.dot(plane.x), d.dot(plane.y))
            })
        }
    };
    assert!(s.cx.active_sketch.is_some(), "the support was accepted");
    frame
}

/// A rectangle sketch on `on` (world corners `a`, `b`), padded `first`
/// along the sketch normal and `second` against it.
fn block(s: &mut Session, on: On, a: DVec2, b: DVec2, first: f64, second: f64) -> FeatureId {
    let frame = start_sketch(s, on);
    assert!(s.run("rectangle"));
    s.point(frame(a), 0.0);
    s.point(frame(b), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(first));
    s.set_field("f_length2", FieldValue::Length(second));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A round pocket on the xy plane, `depth` deep into the block below it.
fn hole_at(s: &mut Session, c: DVec2, r: f64, depth: f64) -> FeatureId {
    let _ = start_sketch(s, On::Xy);
    assert!(s.run("circle"));
    s.point(c, 0.0);
    s.point(c + v(r, 0.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(depth));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

const BLOCK: f64 = 40.0 * 20.0 * 10.0;

fn hole_volume(r: f64, depth: f64) -> f64 {
    std::f64::consts::PI * r * r * depth
}

/// PartBody: Pad.1 (a 40 x 20 x 10 block below the xy plane), Pocket.1 at
/// (10, 10) and Pocket.2 at (30, 10), both r 3, 5 deep.
fn part() -> (Session, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    let pad = block(&mut s, On::Xy, v(0.0, 0.0), v(40.0, 20.0), 0.0, 10.0);
    let p1 = hole_at(&mut s, v(10.0, 10.0), 3.0, 5.0);
    let p2 = hole_at(&mut s, v(30.0, 10.0), 3.0, 5.0);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(
        close(volume(&s), BLOCK - 2.0 * hole_volume(3.0, 5.0)),
        "{}",
        volume(&s)
    );
    (s, pad, p1, p2)
}

/// [`part`] with a boss on the top face of Pad.1: Sketch.4 (on the face)
/// and Pad.2, 4 x 4 x 3.
fn with_boss() -> (Session, FeatureId, FeatureId, FeatureId) {
    let (mut s, pad, p1, _) = part();
    let boss = block(&mut s, On::TopOf(pad), v(18.0, 4.0), v(22.0, 8.0), 3.0, 0.0);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let sketch =
        s.cx.doc
            .feature(boss)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    assert!(matches!(
        s.cx.doc.sketch(sketch).unwrap().support,
        Support::Face(_)
    ));
    assert!(close(
        volume(&s),
        BLOCK - 2.0 * hole_volume(3.0, 5.0) + 48.0
    ));
    (s, pad, p1, boss)
}

fn slot(id: FeatureId) -> FieldValue {
    FieldValue::Slot {
        filled: Some(Pick::Feature(id)),
        active: false,
    }
}

fn in_work_on(s: &mut Session, id: FeatureId) {
    s.click_empty();
    s.click(id, false);
    assert!(s.run("define_in_work_object"));
    assert_eq!(s.notice, None);
}

/// Opens Reorder and fills its boxes.
fn reorder(s: &mut Session, feature: FeatureId, after: FeatureId) {
    s.click_empty();
    assert!(s.run("reorder"));
    assert_eq!(s.active_id(), Some("reorder"));
    s.set_field("f_reorder_feature", slot(feature));
    s.set_field("f_reorder_after", slot(after));
}

// ---- In Work Object on a feature ---------------------------------------------------

#[test]
fn in_work_on_a_feature_leaves_the_rest_of_the_body_out_and_new_features_go_after_it() {
    let (mut s, _, p1, p2) = part();
    let sketch3 = id_of(&s, "Sketch.3");
    let runs = s.update_runs();
    in_work_on(&mut s, p1);
    assert_eq!(s.cx.doc.in_work_feature(), Some(p1));
    assert!(s.cx.underlined(p1), "the in-work feature is underlined");
    assert_eq!(s.cx.build.not_applied, vec![sketch3, p2]);
    // Not applied is not a failure.
    assert!(s.failed_features().is_empty());
    assert!(s.update_diagnosis().is_none());
    assert!(close(volume(&s), BLOCK - hole_volume(3.0, 5.0)));
    assert_eq!(s.update_runs() - runs, 0, "every applied feature is cached");
    // A new feature lands right after it and becomes the In Work Object.
    let p3 = hole_at(&mut s, v(20.0, 4.0), 1.0, 2.0);
    assert_eq!(s.cx.doc.in_work_feature(), Some(p3));
    let at = |id| s.cx.doc.index(id).unwrap();
    assert_eq!(at(p3), at(p1) + 2, "after Pocket.1 and its new sketch");
    assert!(at(p3) < at(sketch3));
    assert!(close(
        volume(&s),
        BLOCK - hole_volume(3.0, 5.0) - hole_volume(1.0, 2.0)
    ));
    // In work on the body again: the whole body.
    let part_body = id_of(&s, "PartBody");
    in_work_on(&mut s, part_body);
    assert!(s.cx.build.not_applied.is_empty());
    assert!(close(
        volume(&s),
        BLOCK - 2.0 * hole_volume(3.0, 5.0) - hole_volume(1.0, 2.0)
    ));
    assert!(s.cx.build.errors.is_empty());
}

#[test]
fn moving_the_in_work_object_back_to_the_end_runs_nothing() {
    let (mut s, _, p1, _) = part();
    let full = volume(&s);
    let runs = s.update_runs();
    in_work_on(&mut s, p1);
    let part_body = id_of(&s, "PartBody");
    in_work_on(&mut s, part_body);
    assert_eq!(s.update_runs() - runs, 0, "the cache has every feature");
    assert!(close(volume(&s), full));
    // The last feature stands for the body.
    let p2 = id_of(&s, "Pocket.2");
    in_work_on(&mut s, p2);
    assert_eq!(s.cx.doc.state.in_work, None);
    // Undo and redo the In Work Object.
    in_work_on(&mut s, p1);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.in_work_feature(), None);
    assert!(s.run("redo"));
    assert_eq!(s.cx.doc.in_work_feature(), Some(p1));
    assert_eq!(s.update_runs() - runs, 0);
}

#[test]
fn an_in_work_feature_is_saved_and_deleting_it_moves_the_in_work_object_back() {
    let (mut s, _, p1, p2) = part();
    in_work_on(&mut s, p1);
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.doc.in_work_feature(), Some(p1));
    assert_eq!(t.cx.build.not_applied, s.cx.build.not_applied);
    // Deleting it: the feature before it (its sketch) takes its place.
    s.click_empty();
    s.click(p1, false);
    assert!(s.run("delete"));
    assert_eq!(
        s.active_id(),
        Some("delete"),
        "The Delete dialog even with no children (H4-a)"
    );
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.in_work_feature(), Some(id_of(&s, "Sketch.2")));
    assert!(s.cx.build.not_applied.contains(&p2));
}

#[test]
fn an_in_work_object_that_is_not_in_the_file_falls_back_and_a_plane_is_refused() {
    let (s, _, _, _) = part();
    let mut file: serde_json::Value = serde_json::from_str(&s.document_text()).unwrap();
    file["document"]["in_work"] = 3.into();
    let mut doc_text = file.to_string();
    // A plane is not a place for features.
    assert_eq!(
        Document::read(&doc_text).unwrap_err().problem,
        Some(crate::doc::Problem::InWork(3))
    );
    // A deleted feature's id: the main body.
    file["document"]["in_work"] = 5000.into();
    file["document"]["next_id"] = 6000.into();
    doc_text = file.to_string();
    let doc = Document::read(&doc_text).expect("opens");
    assert_eq!(doc.in_work_body(), doc.main_body());
    assert_eq!(doc.in_work_feature(), None);
}

// ---- Reorder ------------------------------------------------------------------------

#[test]
fn reorder_moves_a_feature_with_its_sketch_in_one_undo_step() {
    let (mut s, pad, _, p2) = part();
    let before = names(&s);
    let full = volume(&s);
    reorder(&mut s, p2, pad);
    s.ok();
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    assert_eq!(
        names(&s)[4..],
        ["Sketch.1", "Pad.1", "Sketch.3", "Pocket.2", "Sketch.2", "Pocket.1"]
    );
    assert!(close(volume(&s), full));
    assert!(s.cx.build.errors.is_empty());
    assert!(s.run("undo"));
    assert_eq!(names(&s), before);
    // The body as After puts it first: a pocket with no body before it begins
    // negative material.
    let part_body = id_of(&s, "PartBody");
    reorder(&mut s, p2, part_body);
    s.ok();
    assert_eq!(names(&s)[4..6], ["Sketch.3", "Pocket.2"]);
    assert_eq!(s.cx.build.error(p2), None);
}

/// A row dragged onto another one: Reorder, or with Ctrl a copy.
#[test]
fn a_row_dropped_on_another_moves_after_it_or_is_copied() {
    let (mut s, pad, _, p2) = part();
    let before = names(&s);
    assert!(s.can_drag_in_tree(p2));
    assert!(s.tree_drop_text(p2, pad, false).is_ok());
    assert!(s.drop_in_tree(p2, pad, false), "{:?}", s.error);
    assert_eq!(
        names(&s)[4..],
        ["Sketch.1", "Pad.1", "Sketch.3", "Pocket.2", "Sketch.2", "Pocket.1"]
    );
    assert_eq!(s.active_id(), None);
    assert!(s.run("undo"));
    assert_eq!(names(&s), before);
    assert!(s.drop_in_tree(p2, pad, true));
    assert!(names(&s).len() > before.len());
    assert!(s.run("undo"));
    assert_eq!(names(&s), before);
}

#[test]
fn a_drop_that_cannot_be_done_is_refused_before_the_button_is_let_go() {
    // The sketch of the boss stands on a face of the pad.
    let (mut s, pad, _, boss) = with_boss();
    let before = names(&s);
    let why = s.tree_drop_text(pad, boss, false).unwrap_err();
    assert!(why.contains("Sketch.4"), "{why}");
    assert!(!s.drop_in_tree(pad, boss, false));
    assert_eq!(names(&s), before);
}

#[test]
fn a_free_sketch_moves_on_its_own() {
    let (mut s, pad, _, _) = part();
    let _ = start_sketch(&mut s, On::Xy);
    assert!(s.run("circle"));
    s.point(v(5.0, 5.0), 0.0);
    s.point(v(6.0, 5.0), 0.0);
    assert!(s.run("exit_sketch"));
    let free = id_of(&s, "Sketch.4");
    reorder(&mut s, free, pad);
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.index(free), Some(s.cx.doc.index(pad).unwrap() + 1));
}

#[test]
fn reorder_refuses_what_cannot_be_moved_with_a_reason() {
    let (mut s, pad, p1, boss) = with_boss();
    let sketch2 = id_of(&s, "Sketch.2");
    let part_body = id_of(&s, "PartBody");
    let refused = |s: &mut Session, feature, after, key: &str| {
        reorder(s, feature, after);
        let before = names(s);
        s.ok();
        assert_eq!(s.active_id(), Some("reorder"), "{key}: the dialog stays");
        assert_eq!(
            s.error,
            Some(match key {
                "err_reorder_kind" => "err_reorder_kind",
                "err_reorder_absorbed" => "err_reorder_absorbed",
                "err_reorder_self" => "err_reorder_self",
                "err_reorder_before_parent" => "err_reorder_before_parent",
                _ => "err_reorder_after_child",
            })
        );
        assert_eq!(names(s), before, "{key}: nothing moved");
        let note = s.field_text("f_reorder_state");
        s.cancel();
        note
    };
    refused(&mut s, part_body, pad, "err_reorder_kind");
    refused(&mut s, sketch2, pad, "err_reorder_absorbed");
    refused(&mut s, p1, p1, "err_reorder_self");
    // Pad.1 after the boss: the boss's sketch stands on Pad.1's face.
    let note = refused(&mut s, pad, boss, "err_reorder_after_child");
    assert!(note.contains("Sketch.4"), "{note}");
    // The boss first in the body: before Pad.1, whose face it uses.
    let note = refused(&mut s, boss, part_body, "err_reorder_before_parent");
    assert!(note.contains("Pad.1"), "{note}");
    assert!(
        note.starts_with(crate::i18n::tr(Lang::En, "err_reorder_before_parent")),
        "{note}"
    );
    // Missing boxes are said on OK only.
    s.click_empty();
    assert!(s.run("reorder"));
    assert!(s
        .dialog()
        .unwrap()
        .iter()
        .all(|f| f.key != "f_reorder_state"));
    s.ok();
    assert_eq!(s.error, Some("err_reorder_no_feature"));
    s.set_field("f_reorder_feature", slot(p1));
    s.ok();
    assert_eq!(s.error, Some("err_reorder_no_after"));
    s.cancel();
}

#[test]
fn reorder_moves_a_feature_into_another_body_and_keeps_booleans_in_theirs() {
    let (mut s, _, _, p2) = part();
    let sketch3 = id_of(&s, "Sketch.3");
    assert!(s.run("insert_body"));
    let body2 = last(&s);
    let pad2 = block(&mut s, On::Xy, v(20.0, 0.0), v(50.0, 20.0), 0.0, 10.0);
    reorder(&mut s, p2, pad2);
    s.ok();
    assert_eq!(s.active_id(), None, "{:?}", s.error);
    assert_eq!(s.cx.doc.body_of(p2), Some(body2));
    assert_eq!(
        s.cx.doc.body_of(sketch3),
        Some(body2),
        "its sketch went too"
    );
    assert!(s.cx.build.errors.is_empty());
    // A boolean stays in its target body.
    s.click_empty();
    s.click(body2, false);
    assert!(s.run("boolean_add"));
    s.ok();
    let add = last(&s);
    assert!(s.run("insert_body"));
    let pad3 = block(&mut s, On::Xy, v(60.0, 0.0), v(70.0, 10.0), 0.0, 5.0);
    reorder(&mut s, add, pad3);
    s.ok();
    assert_eq!(s.error, Some("err_reorder_boolean"));
    s.cancel();
}

// ---- Deactivate / Activate ---------------------------------------------------------

#[test]
fn deactivate_without_children_is_immediate_and_is_saved() {
    let (mut s, _, _, p2) = part();
    s.click(p2, false);
    assert!(s.run("deactivate"));
    assert_eq!(s.active_id(), None, "nothing depends on it: no dialog");
    assert!(s.cx.doc.feature(p2).unwrap().deactivated);
    assert!(close(volume(&s), BLOCK - hole_volume(3.0, 5.0)));
    assert!(s.failed_features().is_empty(), "deactivated is no failure");
    assert!(s.update_diagnosis().is_none());
    // Saved as a flag on the feature, only where it is set.
    let text = s.document_text();
    assert_eq!(text.matches("\"deactivated\": true").count(), 1);
    assert!(!text.contains("\"deactivated\": false"));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.doc.feature(p2).unwrap().deactivated);
    assert!(close(volume(&t), volume(&s)));
    // Activate, then undo it: one step each.
    s.click_empty();
    s.click(p2, false);
    assert!(s.run("activate"));
    assert_eq!(s.active_id(), None);
    assert!(!s.cx.doc.feature(p2).unwrap().deactivated);
    assert!(close(volume(&s), BLOCK - 2.0 * hole_volume(3.0, 5.0)));
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(p2).unwrap().deactivated);
    assert!(s.run("undo"));
    assert!(!s.cx.doc.feature(p2).unwrap().deactivated);
}

#[test]
fn deactivating_a_parent_lists_its_children_and_takes_them_or_leaves_them_failing() {
    let (mut s, pad, _, boss) = with_boss();
    let sketch4 = id_of(&s, "Sketch.4");
    s.click(pad, false);
    assert!(s.run("deactivate"));
    assert_eq!(s.active_id(), Some("deactivate"));
    let rows: Vec<String> = s
        .list_rows("f_deact_children")
        .iter()
        .map(|r| s.list_row_text(r))
        .collect();
    assert_eq!(rows, ["Child: Sketch.4", "Child: Pad.2"]);
    assert_eq!(
        s.dialog()
            .unwrap()
            .iter()
            .find(|f| f.key == "f_deact_all")
            .unwrap()
            .value,
        FieldValue::Bool(true)
    );
    s.ok();
    for id in [pad, sketch4, boss] {
        assert!(s.cx.doc.feature(id).unwrap().deactivated);
        assert!(
            !s.failed_features().contains(&id),
            "deactivated is no failure"
        );
    }
    // The pockets after the block now begin the body: negative material (negative
    // material), no failure.
    assert!(s.failed_features().is_empty(), "{:?}", s.failed_features());
    // Without the children: they stay and fail with a missing reference.
    assert!(s.run("undo"));
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("deactivate"));
    s.set_field("f_deact_all", FieldValue::Bool(false));
    s.ok();
    assert!(!s.cx.doc.feature(sketch4).unwrap().deactivated);
    assert_eq!(s.cx.build.error(sketch4), Some("err_ref_missing"));
    assert!(s.failed_features().contains(&sketch4));
    assert!(
        s.update_diagnosis().is_some(),
        "the failure opens the window"
    );
}

#[test]
fn activating_a_child_offers_its_deactivated_parents() {
    let (mut s, pad, _, boss) = with_boss();
    let sketch4 = id_of(&s, "Sketch.4");
    let full = volume(&s);
    s.click(pad, false);
    assert!(s.run("deactivate"));
    s.ok();
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("activate"));
    assert_eq!(s.active_id(), Some("activate"));
    assert_eq!(s.list_rows("f_act_parents").len(), 2, "Pad.1 and Sketch.4");
    s.ok();
    for id in [pad, sketch4, boss] {
        assert!(!s.cx.doc.feature(id).unwrap().deactivated);
    }
    assert!(close(volume(&s), full));
    // Without the parents: the boss is active, its sketch is not.
    assert!(s.run("undo"));
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("activate"));
    s.set_field("f_act_all", FieldValue::Bool(false));
    s.ok();
    assert!(!s.cx.doc.feature(boss).unwrap().deactivated);
    assert_eq!(s.cx.build.error(boss), Some("err_ref_missing"));
}

#[test]
fn activating_a_parent_offers_its_deactivated_children() {
    // Deactivate took the children along; Activate offers them back.
    let (mut s, pad, _, boss) = with_boss();
    let sketch4 = id_of(&s, "Sketch.4");
    let full = volume(&s);
    s.click(pad, false);
    assert!(s.run("deactivate"));
    s.ok();
    for id in [pad, sketch4, boss] {
        assert!(s.cx.doc.feature(id).unwrap().deactivated);
    }
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("activate"));
    assert_eq!(s.active_id(), Some("activate"), "the dialog offers them");
    let rows: Vec<String> = s
        .list_rows("f_act_children")
        .iter()
        .map(|r| s.list_row_text(r))
        .collect();
    assert_eq!(rows, ["Child: Sketch.4", "Child: Pad.2"]);
    assert_eq!(
        s.dialog()
            .unwrap()
            .iter()
            .find(|f| f.key == "f_act_all_children")
            .unwrap()
            .value,
        FieldValue::Bool(true)
    );
    s.ok();
    for id in [pad, sketch4, boss] {
        assert!(!s.cx.doc.feature(id).unwrap().deactivated);
    }
    assert!(close(volume(&s), full));
    // One undo step brings all three back to deactivated.
    assert!(s.run("undo"));
    for id in [pad, sketch4, boss] {
        assert!(s.cx.doc.feature(id).unwrap().deactivated);
    }
    // Without the children: only the parent is activated.
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("activate"));
    s.set_field("f_act_all_children", FieldValue::Bool(false));
    s.ok();
    assert!(!s.cx.doc.feature(pad).unwrap().deactivated);
    assert!(s.cx.doc.feature(sketch4).unwrap().deactivated);
    assert!(s.cx.doc.feature(boss).unwrap().deactivated);
}

#[test]
fn undo_and_redo_after_save_as_keep_the_new_name() {
    // The document's name and place are not part of the history.
    let (mut s, _, _, _) = part();
    assert_eq!(s.cx.doc.state.name, "Part1");
    s.saved("C:\\parts\\bracket.kpart".into());
    assert!(!s.cx.doc.is_modified());
    while s.cx.doc.can_undo() {
        assert!(s.run("undo"));
        assert_eq!(s.cx.doc.state.name, "bracket");
        assert!(s.cx.doc.is_modified(), "the part changed, not the name");
    }
    while s.cx.doc.can_redo() {
        assert!(s.run("redo"));
        assert_eq!(s.cx.doc.state.name, "bracket");
    }
    assert!(!s.cx.doc.is_modified(), "redone to the saved state");
    assert_eq!(s.location.as_deref(), Some("C:\\parts\\bracket.kpart"));
}

#[test]
fn deactivate_and_activate_refuse_what_they_cannot_switch() {
    let (mut s, _, p1, p2) = part();
    // Nothing selected: the dialog with an empty box; OK says what is missing.
    s.click_empty();
    assert!(s.run("deactivate"));
    assert_eq!(s.active_id(), Some("deactivate"));
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_deact_state"));
    s.ok();
    assert_eq!(s.error, Some("err_deact_none"));
    // A body in the box: refused with the reason.
    s.click(id_of(&s, "PartBody"), false);
    assert!(!s.field_text("f_deact_state").is_empty());
    s.ok();
    assert_eq!(s.error, Some("err_deact_kind"));
    s.cancel();
    // Activate on an active feature: picked, then refused with the note.
    s.click_empty();
    assert!(s.run("activate"));
    s.click(p1, false);
    assert!(s.field_text("f_deact_state").contains("deactivated"));
    s.ok();
    assert_eq!(s.error, Some("err_act_kind"));
    s.cancel();
    assert!(!s.cx.doc.feature(p2).unwrap().deactivated);
}

// ---- Delete with dependents ----------------------------------------------------------

#[test]
fn delete_with_children_on_or_off() {
    let (mut s, pad, _, boss) = with_boss();
    let sketch4 = id_of(&s, "Sketch.4");
    s.click(pad, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"));
    let rows: Vec<String> = s
        .list_rows("f_delete_children")
        .iter()
        .map(|r| s.list_row_text(r))
        .collect();
    assert_eq!(rows, ["Child: Sketch.4", "Child: Pad.2"]);
    // Off: the children stay, with a broken reference, and fail.
    s.set_field("f_delete_all", FieldValue::Bool(false));
    s.ok();
    assert!(s.cx.doc.feature(pad).is_none());
    assert!(s.cx.doc.feature(sketch4).is_some() && s.cx.doc.feature(boss).is_some());
    assert_eq!(s.cx.build.error(sketch4), Some("err_ref_missing"));
    // Such a part saves and opens (a broken reference is no file error).
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None), "{:?}", t.notice_problem);
    assert_eq!(t.cx.build.error(sketch4), Some("err_ref_missing"));
    // One undo step; on: everything goes.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(pad).is_some());
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("delete"));
    s.ok();
    for id in [pad, sketch4, boss] {
        assert!(s.cx.doc.feature(id).is_none());
    }
    // The pockets now begin the body: negative material, no failure.
    assert!(s.failed_features().is_empty(), "{:?}", s.failed_features());
}

// ---- Copy / Cut / Paste ------------------------------------------------------------------

#[test]
fn paste_copies_a_feature_with_its_sketch_and_graphics_under_new_names() {
    let (mut s, _, p1, _) = part();
    let sketch2 = id_of(&s, "Sketch.2");
    s.cx.doc.state.graphics.set(
        p1,
        crate::graphics::Graphics {
            fill: Some([1, 2, 3]),
            ..Default::default()
        },
    );
    s.click(p1, false);
    assert!(s.run("copy"));
    assert_eq!(
        s.cx.clipboard.features.len(),
        2,
        "the pocket and its sketch"
    );
    let count = s.cx.doc.state.features.len();
    assert!(s.run("paste"));
    assert_eq!(s.cx.doc.state.features.len(), count + 2);
    let (sk, pocket) = (id_of(&s, "Sketch.4"), id_of(&s, "Pocket.3"));
    assert_eq!(
        s.cx.selection,
        vec![SelItem::Feature(sk), SelItem::Feature(pocket)]
    );
    assert_eq!(
        s.cx.doc.feature(pocket).unwrap().kind.profile_sketch(),
        Some(sk),
        "the copy uses the copied sketch"
    );
    assert_ne!(sk, sketch2);
    assert_eq!(s.cx.doc.state.graphics.of(pocket).fill, Some([1, 2, 3]));
    // Where the first one has cut already, the copy says that it cuts nothing.
    assert_eq!(s.cx.build.errors, [(pocket, "warn_removes_nothing")]);
    // One undo step.
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), count);
}

#[test]
fn a_reference_outside_the_copied_set_is_kept_when_it_comes_before_the_paste() {
    let (mut s, pad, _, boss) = with_boss();
    let sketch1 = id_of(&s, "Sketch.1");
    s.click(boss, false);
    assert!(s.run("copy"));
    assert!(s.run("paste"));
    let copy = id_of(&s, "Sketch.5");
    assert_eq!(
        s.cx.doc.sketch(copy).unwrap().support.feature(),
        pad,
        "Pad.1 comes before the paste"
    );
    // It is made, in the place of the first boss, and says that.
    let again = id_of(&s, "Pad.3");
    assert_eq!(s.cx.build.errors, [(again, "warn_adds_nothing")]);
    // Pasted before Pad.1 (in work on its sketch): the face is not there
    // yet, the reference is broken and the copy fails.
    in_work_on(&mut s, sketch1);
    s.click_empty();
    assert!(s.run("paste"));
    let broken = id_of(&s, "Sketch.6");
    assert_eq!(s.cx.doc.sketch(broken).unwrap().support.feature(), BROKEN);
    assert_eq!(s.cx.build.error(broken), Some("err_ref_missing"));
    assert!(s.failed_features().contains(&broken));
}

#[test]
fn pasting_a_body_selects_only_the_new_body() {
    let (mut s, _, _, _) = part();
    s.click(id_of(&s, "PartBody"), false);
    assert!(s.run("copy"));
    assert!(s.run("paste"));
    let body2 = id_of(&s, "Body.2");
    assert_eq!(
        s.cx.selection,
        vec![SelItem::Feature(body2)],
        "the pasted features are not selected with it"
    );
    assert!(
        s.cx.doc.state.features.len() > 5,
        "its features were copied"
    );
}

#[test]
fn paste_into_another_body_and_cut() {
    let (mut s, _, p1, p2) = part();
    let full = volume(&s);
    assert!(s.run("insert_body"));
    let body2 = last(&s);
    block(&mut s, On::Xy, v(0.0, 30.0), v(40.0, 50.0), 0.0, 10.0);
    let both = volume(&s);
    s.click_empty();
    s.click(p1, false);
    assert!(s.run("copy"));
    s.click_empty();
    s.click(body2, false);
    assert!(s.run("paste"));
    let copy = id_of(&s, "Pocket.3");
    assert_eq!(s.cx.doc.body_of(copy), Some(body2));
    // The copy's circle lies outside Body.2's block: nothing removed.
    assert!(close(volume(&s), both));
    // Cut: copy, then delete what was copied.
    s.click_empty();
    s.click(p2, false);
    assert!(s.run("cut"));
    assert!(s.cx.doc.feature(p2).is_none());
    assert!(s.cx.doc.feature(id_of(&s, "Sketch.2")).is_some());
    assert!(
        !names(&s).contains(&"Sketch.3".to_string()),
        "its sketch went too"
    );
    s.click_empty();
    s.click(id_of(&s, "PartBody"), false);
    assert!(s.run("paste"));
    assert!(close(volume(&s), both), "the hole is back");
    assert!(close(full + (both - full), volume(&s)));
    // New keeps the clipboard (several documents, workspace.md): it
    // pastes into the new part as into another document.
    assert!(s.enabled("paste"));
    s.cx.doc.mark_saved();
    assert!(s.run("new"));
    assert!(s.enabled("paste"));
}

// ---- Rename ---------------------------------------------------------------------------------

#[test]
fn a_rename_runs_no_feature_and_the_messages_use_the_new_name() {
    let (mut s, pad, p1, _) = with_boss();
    let sketch4 = id_of(&s, "Sketch.4");
    s.click(p1, false);
    assert!(s.run("rename"));
    assert_eq!(s.active_id(), Some("object_properties"));
    assert_eq!(s.cx.field_focus, Some("p_name"));
    let runs = s.update_runs();
    s.set_field_text("p_name", "Bore");
    s.ok();
    assert_eq!(s.cx.doc.feature(p1).unwrap().name, "Bore");
    assert_eq!(s.update_runs() - runs, 0, "a rename runs nothing");
    // A failure kept in the cache shows the name of now.
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("deactivate"));
    s.set_field("f_deact_all", FieldValue::Bool(false));
    s.ok();
    s.click_empty();
    s.click(sketch4, false);
    assert!(s.run("rename"));
    s.set_field_text("p_name", "Boss sketch");
    s.ok();
    assert_eq!(s.cx.doc.feature(sketch4).unwrap().name, "Boss sketch");
    assert!(s.cx.build.error(sketch4).is_some());
}

// ---- Parents / Children -------------------------------------------------------------------

#[test]
fn parents_children_shows_both_sides_and_recentres() {
    let (mut s, pad, _, boss) = with_boss();
    let sketch4 = id_of(&s, "Sketch.4");
    let steps = s.journal().steps.len();
    s.click(sketch4, false);
    assert!(s.run("parents_children"));
    let pc = s.parents_children().unwrap();
    assert_eq!(
        (pc.center, pc.parents, pc.children),
        (sketch4, vec![pad], vec![boss])
    );
    assert!(s.parents_children_center(pad));
    let pc = s.parents_children().unwrap();
    assert_eq!(pc.parents, vec![id_of(&s, "Sketch.1")]);
    assert_eq!(pc.children, vec![sketch4]);
    s.parents_children_close();
    assert!(s.parents_children().is_none());
    assert!(!s.parents_children_center(pad), "closed");
    // A window of its own: only the click is in the journal.
    assert!(!s
        .journal()
        .steps
        .iter()
        .any(|st| matches!(st, Step::Run { command, .. } if command == "parents_children")));
    assert_eq!(s.journal().steps.len(), steps + 1);
}

// ---- Journal -----------------------------------------------------------------------

#[test]
fn reorder_deactivate_and_paste_replay_from_the_journal() {
    let (mut a, pad, p1, p2) = part();
    reorder(&mut a, p2, pad);
    a.ok();
    a.click_empty();
    a.click(p1, false);
    assert!(a.run("deactivate"));
    a.click_empty();
    a.click(p2, false);
    assert!(a.run("copy"));
    assert!(a.run("paste"));
    in_work_on(&mut a, p2);
    assert!(a.cx.build.errors.is_empty());
    let journal = Journal::parse(&a.journal().text()).expect("the journal reads back");
    let mut b = Session::new();
    let result = b.replay(&journal);
    assert_eq!(result.failure, None);
    assert_eq!(
        serde_json::to_string(&a.cx.doc.state).unwrap(),
        serde_json::to_string(&b.cx.doc.state).unwrap()
    );
    assert!(close(volume(&a), volume(&b)));
}

/// Removes below `v` what has members of the same names but no ids of this
/// document: every external link (`"link"`), and what a pick was (`"seen"`),
/// whose `"of"` is a count.
fn drop_others(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            map.remove("link");
            map.remove("seen");
            map.values_mut().for_each(drop_others);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(drop_others),
        _ => {}
    }
}

#[test]
fn every_kind_is_remapped_by_paste() {
    // The test document of the format holds every kind: mapping every id
    // to 0 leaves no reference behind.
    let doc = crate::test_support::all_features();
    for f in &doc.state.features {
        let mut kind = f.kind.clone();
        kind.remap_ids(&mut |_| BROKEN);
        assert!(
            kind.depends_on().iter().all(|&d| d == BROKEN),
            "{}: {:?}",
            f.name,
            kind.depends_on()
        );
        // Face names keep no other feature id either. An external link
        // names the features of its source document: not this one's, so
        // paste keeps it as it is.
        let mut value = serde_json::to_value(&kind).unwrap();
        drop_others(&mut value);
        let text = value.to_string();
        for g in &doc.state.features {
            let id = g.id.0;
            for pattern in [
                format!("\"feature\":{id},"),
                format!("\"of\":{id},"),
                format!("\"sketch\":{id},"),
                format!("\"Plane\":{id}}}"),
                format!("\"body\":{id}}}"),
            ] {
                assert!(!text.contains(&pattern), "{}: {pattern} in {text}", f.name);
            }
        }
    }
}

#[test]
fn the_sample_keeps_its_tree_state() {
    let mut s = Session::new();
    let text = include_str!("../../../kangal-core/tests/samples/tree_state.kpart");
    assert!(s.opened(text, None));
    let deactivated: Vec<&str> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| f.deactivated)
            .map(|f| f.name.as_str())
            .collect();
    assert_eq!(deactivated, ["Pocket.2"]);
    assert_eq!(s.cx.doc.in_work_feature(), Some(id_of(&s, "Pocket.3")));
    assert_eq!(
        s.cx.build.not_applied.len(),
        2,
        "the pasted copy and its sketch"
    );
    assert!(names(&s).contains(&"Pocket.4".to_string()));
}

#[test]
fn shapes_of_kinds_are_named_by_their_base() {
    assert_eq!(FeatureKind::Body.base_name(), "Body");
}

/// Deleting a feature that nothing depends on opens the Delete dialog too;
/// Cancel deletes nothing, OK deletes it in one undo step.
#[test]
fn deleting_a_lone_feature_asks_through_the_delete_dialog() {
    let (mut s, _, p1, p2) = part();
    let before = s.cx.doc.to_json_at(None);
    s.click_empty();
    s.click(p2, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"));
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.to_json_at(None), before, "Cancel deletes nothing");
    s.click_empty();
    s.click(p2, false);
    assert!(s.run("delete"));
    s.ok();
    assert!(s.cx.doc.feature(p2).is_none());
    assert!(s.cx.doc.feature(p1).is_some());
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.to_json_at(None), before);
}
