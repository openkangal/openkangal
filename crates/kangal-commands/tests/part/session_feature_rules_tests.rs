// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rules every Part Design feature dialog follows (docs/design/
//! features.md §11), and the check of a loaded file (`Document::check`):
//! driven through the session like a user.

use crate::body::Word;
use crate::command::{FieldValue, SelItem};
use crate::doc::{Document, FeatureId, Problem};
use crate::dress_up::KERNEL_RUNS;
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Ref, SketchEntity};
use glam::DVec2;
use serde_json::Value;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// Sketch.1 on the xy plane: a 40 x 20 rectangle (elements 1..4: y = 0,
/// x = 40, y = 20, x = 0), line 1 held horizontal. Left selected.
fn rectangle(s: &mut Session) -> FeatureId {
    assert!(s.run("sketch"));
    s.click(id_of(s, "xy plane"), false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    sk.constrain(ConstraintKind::Horizontal {
        line: Ref::curve(ElementId(1)),
    });
    assert!(s.run("exit_sketch"));
    sketch
}

/// A 40 x 20 x 10 block (Pad.1 of Sketch.1).
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    rectangle(&mut s);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = last(&s);
    s.click_empty();
    (s, pad)
}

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

/// Clicks the top edge of the block at y = 0.
fn click_top_front(s: &mut Session, pad: FeatureId) {
    let mut faces = vec![face(pad, Role::EndCap, 1), face(pad, Role::Side, 1)];
    faces.sort();
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&SubName::Edge(faces.into())).unwrap();
    let body = shape.feature;
    s.click_sub(body, sub, true);
}

fn runs() -> usize {
    KERNEL_RUNS.with(|n| n.get())
}

fn rows(s: &Session) -> Vec<&'static str> {
    s.dialog().unwrap().iter().map(|f| f.key).collect()
}

// ---- dress-up dialogs ---------------------------------------------------------

#[test]
fn a_dress_up_dialog_runs_the_kernel_only_when_its_inputs_change() {
    for (id, value_key, value) in [
        ("edge_chamfer", "f_chamfer_length1", 2.0),
        ("edge_fillet", "f_fillet_radius", 2.0),
    ] {
        let (mut s, pad) = block();
        assert!(s.run(id));
        let start = runs();
        // An empty box: nothing to compute.
        s.refresh();
        assert_eq!(runs(), start, "{id}");
        click_top_front(&mut s, pad);
        assert_eq!(runs(), start + 1, "{id}: the pick changes the objects");
        assert!(s.preview.is_some());
        // Refreshes that change nothing the feature depends on: a hover, a
        // repeated value, another update.
        s.hover(v(1.0, 1.0), 0.1);
        s.set_field(value_key, FieldValue::Length(1.5));
        let after_value = runs();
        assert_eq!(after_value, start + 2, "{id}: a new value");
        s.set_field(value_key, FieldValue::Length(1.5));
        s.refresh();
        s.refresh();
        assert_eq!(runs(), after_value, "{id}: nothing changed");
        assert!(s.preview.is_some(), "{id}: the cached preview stays");
        // OK uses the result as it stands: no extra dialog run (the update of
        // the document then applies the new feature once).
        s.set_field(value_key, FieldValue::Length(value));
        let before_ok = runs();
        s.ok();
        assert_eq!(s.error, None, "{id}");
        assert_eq!(runs(), before_ok + 1, "{id}: the update only");
    }
}

#[test]
fn a_dress_up_dialog_recomputes_when_the_body_before_it_changes() {
    let (mut s, pad) = block();
    assert!(s.run("edge_chamfer"));
    click_top_front(&mut s, pad);
    s.set_field("f_chamfer_length1", FieldValue::Length(8.0));
    assert!(s.preview.is_some(), "8 mm fits a 10 mm block");
    // The pad changes under the open dialog (an agent edits the document):
    // the body before the chamfer is another one, so the chamfer runs again.
    s.cx.doc.checkpoint();
    if let Some(crate::doc::FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
        p.first.length = 5.0;
    }
    let before = runs();
    s.refresh();
    assert!(runs() > before);
    assert!(s.preview.is_none());
    assert!(s.field_text("f_chamfer_state").contains("does not fit"));
    s.ok();
    assert_eq!(s.error, Some("err_chamfer_fit"));
}

// ---- the note row and OK ------------------------------------------------------------

#[test]
fn pad_and_pocket_say_why_their_values_cannot_make_the_tool() {
    let mut s = Session::new();
    rectangle(&mut s);
    s.click_empty();
    // Nothing chosen: no note while the dialog is open, OK says what is
    // missing.
    assert!(s.run("pocket"));
    assert!(!rows(&s).contains(&"f_extrude_state"));
    s.ok();
    assert_eq!(s.error, Some("err_no_profile"));
    s.cancel();
    // Up to a plane parallel to the extrusion: the note says why, OK is
    // refused with the same reason and the dialog stays.
    let sketch = id_of(&s, "Sketch.1");
    s.click(sketch, false);
    assert!(s.run("pad"));
    s.set_field(
        "f_type",
        FieldValue::Choice {
            options: crate::commands::LIMIT_TYPES,
            selected: 3,
        },
    );
    s.click(id_of(&s, "yz plane"), false);
    assert!(rows(&s).contains(&"f_extrude_state"));
    assert_eq!(
        s.field_text("f_extrude_state"),
        tr(s.lang, "err_limit_parallel")
    );
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_limit_parallel"));
    assert_eq!(s.active_id(), Some("pad"));
    // Back to a dimension: the note goes, OK makes the pad.
    s.set_field(
        "f_type",
        FieldValue::Choice {
            options: crate::commands::LIMIT_TYPES,
            selected: 0,
        },
    );
    assert!(!rows(&s).contains(&"f_extrude_state"));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.feature(last(&s)).unwrap().name, "Pad.1");
}

#[test]
fn every_feature_ok_is_one_undo_step_that_selects_the_new_feature() {
    let (mut s, pad) = block();
    for (id, pick) in [("edge_chamfer", true), ("part_translation", false)] {
        let before = s.cx.doc.state.features.len();
        assert!(s.run(id));
        if pick {
            click_top_front(&mut s, pad);
        } else {
            s.click(id_of(&s, "xy plane"), false);
        }
        s.ok();
        assert_eq!(s.error, None, "{id}");
        let made = last(&s);
        assert_eq!(s.cx.doc.state.features.len(), before + 1, "{id}");
        assert_eq!(s.cx.selection, vec![SelItem::Feature(made)], "{id}");
        assert!(s.run("undo"));
        assert_eq!(s.cx.doc.state.features.len(), before, "{id}");
        assert!(s.run("redo"));
        assert_eq!(last(&s), made, "{id}");
        s.click_empty();
    }
}

// ---- previews --------------------------------------------------------------------

#[test]
fn a_transformation_preview_is_drawn_instead_of_the_body() {
    let (mut s, _pad) = block();
    let body = s.cx.build.shapes[0].feature;
    assert!(s.run("part_translation"));
    // No direction yet: no preview, the body is drawn as it is.
    assert_eq!(s.preview_replaces(), None);
    assert!(s.visible().solids.iter().any(|sh| sh.feature == body));
    s.click(id_of(&s, "xy plane"), false);
    assert!(s.preview.is_some());
    assert_eq!(s.preview_replaces(), Some(body));
    let shown = s.visible();
    assert!(shown.solids.iter().all(|sh| sh.feature != body));
    assert!(shown.replaced.iter().any(|sh| sh.feature == body));
    s.cancel();
    assert!(s.visible().solids.iter().any(|sh| sh.feature == body));
}

// ---- failure text in the session's language -------------------------------------------

#[test]
fn a_failure_is_kept_as_words_and_written_out_when_shown() {
    let (mut s, pad) = block();
    assert!(s.run("edge_chamfer"));
    click_top_front(&mut s, pad);
    s.set_field("f_chamfer_length1", FieldValue::Length(12.0));
    s.ok();
    assert_eq!(s.error, Some("err_chamfer_fit"));
    s.set_field("f_chamfer_length1", FieldValue::Length(8.0));
    s.ok();
    let chamfer = last(&s);
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    // The build keeps the failure as data: the faces by feature name, role
    // and element, no text in any language.
    let failure = s.cx.build.failure(chamfer).expect("the chamfer failed");
    assert_eq!(failure.key, "err_chamfer_fit");
    let detail = failure.detail.clone().expect("the faces");
    assert!(detail
        .0
        .iter()
        .any(|w| matches!(w, Word::Face { feature, .. } if feature == "Pad.1")));
    assert!(
        detail.0.iter().all(|w| !matches!(w, Word::Raw(_))),
        "{detail:?}"
    );
    // Written out in the language asked for, the same way everywhere.
    for lang in [Lang::En, Lang::Tr] {
        let text = s.cx.build.error_text(lang, chamfer).unwrap();
        assert_eq!(text, failure.text(lang));
        assert!(text.starts_with(tr(lang, "err_chamfer_fit")), "{text}");
        // The 8 chamfer on the 5 high block cuts through its bottom: the face
        // it would cut is named, not the faces it runs on.
        let start = format!("Pad.1\\{}.1", tr(lang, "role_start_cap"));
        assert!(text.contains(&start), "{text}");
    }
    // The dialog's note follows the session's language.
    s.activate(chamfer);
    for lang in [Lang::En, Lang::Tr] {
        s.lang = lang;
        assert_eq!(s.field_text("f_chamfer_state"), failure.text(lang));
    }
}

// ---- the check of a loaded file ----------------------------------------------------------

/// A saved part with a constrained sketch, a pad and a chamfer, as JSON.
fn part() -> Value {
    let (mut s, pad) = block();
    assert!(s.run("edge_chamfer"));
    click_top_front(&mut s, pad);
    s.ok();
    assert_eq!(s.error, None);
    serde_json::from_str(&s.document_text()).unwrap()
}

/// The feature called `name` in a saved part.
fn feature<'a>(file: &'a mut Value, name: &str) -> &'a mut Value {
    file["document"]["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

/// Opens a broken file: refused with `err_file_format` and the problem.
fn refused(file: &Value) -> Problem {
    let text = file.to_string();
    let e = Document::read(&text).expect_err("the file is refused");
    assert_eq!(e.key, "err_file_format");
    assert_eq!(Document::from_json(&text).err(), Some("err_file_format"));
    let problem = e.problem.expect("the check names the problem");
    // The session shows the reason with the notice, in its language.
    let mut s = Session::new();
    assert!(!s.opened(&text, None));
    assert_eq!(s.notice, Some("err_file_format"));
    for lang in [Lang::En, Lang::Tr] {
        s.lang = lang;
        let notice = s.notice_text().unwrap();
        assert!(notice.starts_with(tr(lang, "err_file_format")), "{notice}");
        assert!(notice.contains(&problem.text(lang)), "{notice}");
    }
    s.dismiss_notice();
    assert_eq!(s.notice_text(), None);
    problem
}

#[test]
fn a_well_formed_part_passes_the_check() {
    let file = part();
    let doc = Document::read(&file.to_string()).expect("the part opens");
    assert_eq!(doc.check(), Ok(()));
    assert_eq!(Document::new().check(), Ok(()));
}

#[test]
fn a_file_with_a_duplicate_feature_id_is_refused() {
    let mut file = part();
    let first = feature(&mut file, "xy plane")["id"].clone();
    feature(&mut file, "yz plane")["id"] = first.clone();
    assert_eq!(
        refused(&file),
        Problem::DuplicateId(first.as_u64().unwrap())
    );
}

#[test]
fn a_file_whose_next_id_is_in_use_is_refused() {
    let mut file = part();
    let used = feature(&mut file, "Chamfer.1")["id"].as_u64().unwrap();
    file["document"]["next_id"] = used.into();
    assert_eq!(refused(&file), Problem::NextId { next: used, used });
    let text = refused(&file).text(Lang::En);
    assert!(text.contains(&format!("({used})")), "{text}");
}

#[test]
fn a_file_that_refers_to_missing_features_is_refused() {
    // A pad's profile, a sketch's support, a dress-up's face: each refers
    // to feature 999.
    let mut file = part();
    feature(&mut file, "Pad.1")["kind"]["Pad"]["sketch"] = 999.into();
    assert_eq!(
        refused(&file),
        Problem::MissingFeature {
            feature: "Pad.1".into(),
            missing: 999
        }
    );
    let mut file = part();
    feature(&mut file, "Sketch.1")["kind"]["Sketch"]["support"] = serde_json::json!({"Plane": 999});
    assert_eq!(
        refused(&file),
        Problem::MissingFeature {
            feature: "Sketch.1".into(),
            missing: 999
        }
    );
    let mut file = part();
    let chamfer = &mut feature(&mut file, "Chamfer.1")["kind"]["Chamfer"];
    // An edge is written with its ends: `{"faces": [...], "ends": ...}`.
    chamfer["objects"][0]["Edge"]["faces"][0]["feature"] = 999.into();
    assert_eq!(
        refused(&file),
        Problem::MissingFeature {
            feature: "Chamfer.1".into(),
            missing: 999
        }
    );
}

/// Sketch.1's data in a saved part.
fn sketch_of(file: &mut Value) -> &mut Value {
    &mut feature(file, "Sketch.1")["kind"]["Sketch"]
}

#[test]
fn a_file_with_inconsistent_sketch_ids_is_refused() {
    // Two elements with one id.
    let mut file = part();
    let sk = sketch_of(&mut file);
    sk["elements"][1]["id"] = 1.into();
    assert_eq!(
        refused(&file),
        Problem::DuplicateElement {
            sketch: "Sketch.1".into(),
            element: 1
        }
    );
    // The next element id is in use.
    let mut file = part();
    let sk = sketch_of(&mut file);
    sk["next_element"] = 4.into();
    assert_eq!(
        refused(&file),
        Problem::NextElement {
            sketch: "Sketch.1".into(),
            next: 4,
            used: 4
        }
    );
    // The next constraint id is in use.
    let mut file = part();
    let sk = sketch_of(&mut file);
    sk["next_constraint"] = 1.into();
    assert_eq!(
        refused(&file),
        Problem::NextConstraint {
            sketch: "Sketch.1".into(),
            next: 1,
            used: 1
        }
    );
    // A constraint on an element the sketch does not have.
    let mut file = part();
    let sk = sketch_of(&mut file);
    sk["constraints"][0]["kind"]["Horizontal"]["line"]["geom"]["Element"] = 9.into();
    assert_eq!(
        refused(&file),
        Problem::MissingElement {
            sketch: "Sketch.1".into(),
            constraint: 1,
            element: 9
        }
    );
}
