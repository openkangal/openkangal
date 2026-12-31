// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keep measure (docs/design/measure.md "Keep measure"): a measure kept as a
//! feature, its values recomputed on update, a lost reference, delete with its
//! children, the dialog reopened, save and open.

use crate::command::{FieldValue, Unit};
use crate::common::plates::{face_where, field, id_of, is_cylinder, plane_face, plate_with_hole};
use crate::doc::{FeatureId, FeatureKind};
use crate::measure::{MeasureDef, MeasureMode};
use crate::session::Session;
use glam::DVec3;

/// The value of reading `key` of a kept measure.
fn reading(s: &Session, id: FeatureId, key: &str) -> f64 {
    let (_, report) = s
        .kept_measures()
        .iter()
        .find(|(m, _)| *m == id)
        .unwrap_or_else(|| panic!("no readings for {id:?}"));
    report
        .rows
        .iter()
        .find_map(|f| match (f.key == key, f.value) {
            (true, FieldValue::Reading { value, .. }) => Some(value),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no reading {key}"))
}

fn selected(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [crate::command::SelItem::Feature(id)] => *id,
        other => panic!("{other:?}"),
    }
}

/// Measure Between from the top face to the bottom face of the plate,
/// kept.
fn kept_thickness(s: &mut Session) -> FeatureId {
    let body = id_of(s, "PartBody");
    let top = plane_face(s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    let bottom = plane_face(s, -DVec3::Z, DVec3::ZERO);
    s.click_empty();
    assert!(s.run("measure_between"));
    s.click_sub(body, top, false);
    s.click_sub(body, bottom, false);
    assert_eq!(field(s, "f_m_keep"), FieldValue::Bool(false));
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    selected(s)
}

#[test]
fn a_kept_measure_is_a_feature_whose_values_follow_the_update() {
    let mut s = plate_with_hole();
    let m = kept_thickness(&mut s);
    let f = s.cx.doc.feature(m).unwrap();
    assert_eq!(f.name, "Measure.1");
    let FeatureKind::Measure(def) = &f.kind else {
        panic!("{:?}", f.kind)
    };
    assert_eq!(def.mode, MeasureMode::Between);
    assert_eq!(def.references.len(), 2);
    // In the In Work Object (PartBody), after the pad.
    assert_eq!(s.cx.doc.container_of(m), Some(id_of(&s, "PartBody")));
    assert!(s.cx.doc.tree().contains(&(m, 2)), "a row under PartBody");
    assert!((reading(&s, m, "f_m_distance") - 20.0).abs() < 1e-9);
    // The view draws its label.
    let (_, report) = &s.kept_measures()[0];
    assert_eq!(report.overlay.labels.len(), 1);
    // A thicker plate: the value follows.
    let pad = id_of(&s, "Pad.1");
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(30.0));
    s.ok();
    assert!(s.cx.build.error(m).is_none());
    assert!((reading(&s, m, "f_m_distance") - 30.0).abs() < 1e-9);
    // Undo, redo.
    assert!(s.run("undo"));
    assert!((reading(&s, m, "f_m_distance") - 20.0).abs() < 1e-9);
    assert!(s.run("redo"));
    assert!((reading(&s, m, "f_m_distance") - 30.0).abs() < 1e-9);
}

#[test]
fn keep_measure_on_an_item_and_without_the_box_nothing_is_kept() {
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    let count = s.cx.doc.state.features.len();
    // Unchecked: nothing is kept, no undo step.
    assert!(s.run("measure_item"));
    s.click_sub(body, face_where(&s, is_cylinder), false);
    s.ok();
    assert_eq!(s.cx.doc.state.features.len(), count);
    // Checked on the hole: the radius is kept.
    assert!(s.run("measure_item"));
    s.click_sub(body, face_where(&s, is_cylinder), false);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    let m = selected(&s);
    assert!((reading(&s, m, "f_m_radius") - 10.0).abs() < 1e-9);
    // Keeping an empty measure is refused with a reason.
    assert!(s.run("measure_item"));
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_measure_keep_empty"));
    s.cancel();
    // In the Sketcher there is no Keep measure row.
    let xy = id_of(&s, "xy plane");
    assert!(s.run("sketch"));
    s.click(xy, false);
    assert!(s.run("measure_item"));
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_m_keep"));
    s.cancel();
}

#[test]
fn a_lost_reference_fails_the_measure_and_delete_takes_it_with_its_source() {
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    // A measure of the hole's face: removing the hole loses it.
    assert!(s.run("measure_item"));
    s.click_sub(body, face_where(&s, is_cylinder), false);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    let m = selected(&s);
    let FeatureKind::Measure(def) = &s.cx.doc.feature(m).unwrap().kind else {
        panic!()
    };
    let source = def.references[0].features();
    assert!(!source.is_empty());
    // The measure depends on what made the face.
    for f in &source {
        assert!(s.cx.doc.users_of(*f).contains(&m));
    }
    // Deleting the source deletes the measure with it.
    s.click(source[0], false);
    assert!(s.run("delete") || s.active_id() == Some("delete"));
    if s.active_id() == Some("delete") {
        s.ok();
    }
    assert!(s.cx.doc.feature(m).is_none(), "deleted with its source");
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(m).is_some());
    // A measure whose face is gone (a reference renamed away) fails.
    if let Some(FeatureKind::Measure(def)) = s.cx.doc.feature_mut(m).map(|f| &mut f.kind) {
        def.references = vec![crate::doc::Reference::Plane(FeatureId(987_654))];
    }
    assert!(s.run("fit_all"));
    assert!(s.cx.build.error(m).is_some());
    assert!(s.kept_measures().iter().all(|(id, _)| *id != m));
    // The measure itself is deletable.
    assert!(s.cx.doc.deletable(m));
}

#[test]
fn a_double_click_reopens_the_dialog_on_the_kept_measure() {
    let mut s = plate_with_hole();
    let m = kept_thickness(&mut s);
    s.click_empty();
    s.activate(m);
    assert_eq!(s.active_id(), Some("measure_between"));
    assert!(
        (match field(&s, "f_m_distance") {
            FieldValue::Reading { value, unit, .. } => {
                assert_eq!(unit, Unit::Length);
                value
            }
            other => panic!("{other:?}"),
        } - 20.0)
            .abs()
            < 1e-9
    );
    // No Keep row while redefining; OK with another face redefines it.
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_m_keep"));
    let body = id_of(&s, "PartBody");
    s.click_sub(body, face_where(&s, is_cylinder), false);
    s.ok();
    assert_eq!(s.error, None);
    let count =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Measure(_)))
            .count();
    assert_eq!(count, 1, "redefined, not added");
    assert!(reading(&s, m, "f_m_distance") < 20.0);
}

#[test]
fn a_kept_measure_is_saved_and_read_back() {
    let mut s = plate_with_hole();
    let m = kept_thickness(&mut s);
    let text = s.document_text();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], crate::doc::FORMAT_VERSION);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    assert!((reading(&t, m, "f_m_distance") - 20.0).abs() < 1e-9);
    // Hidden: the label is not drawn, the values are kept.
    t.click(m, false);
    assert!(t.run("hide_show"));
    assert!(t.cx.doc.feature(m).unwrap().hidden);
    assert!(!t.kept_measures().is_empty());
    let _ = MeasureDef::arity(MeasureMode::Item);
}

/// The plate with a hole, a kept Measure
/// Between (top to bottom face) and a kept Measure Item (the hole).
fn whole_part() -> Session {
    let mut s = plate_with_hole();
    kept_thickness(&mut s);
    let body = id_of(&s, "PartBody");
    assert!(s.run("measure_item"));
    s.click_sub(body, face_where(&s, is_cylinder), false);
    s.set_field("f_m_keep", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    s
}

#[test]
fn a_saved_part_keeps_its_measures() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let between = id_of(&s, "Measure.1");
    let item = id_of(&s, "Measure.2");
    assert!((reading(&s, between, "f_m_distance") - 20.0).abs() < 1e-9);
    assert!((reading(&s, item, "f_m_radius") - 10.0).abs() < 1e-9);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
}
