// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the part document: reading, unknown fields, identity and undo.

use super::*;
use crate::sketch::SketchEntity;
use glam::DVec2;
use serde_json::Value;

/// A part with a constrained line.
const LINE: &str = r#"{
      "format": "kpart",
      "version": 1,
      "document": {
        "name": "lines",
        "features": [
          { "id": 1, "name": "xy plane", "hidden": false,
            "kind": { "Plane": { "origin": [0.0, 0.0, 0.0], "x": [1.0, 0.0, 0.0], "y": [0.0, 1.0, 0.0] } } },
          { "id": 3, "name": "PartBody", "hidden": false, "kind": "Body" },
          { "id": 2, "name": "Sketch.1", "hidden": false,
            "kind": { "Sketch": { "support": { "Plane": 1 },
              "elements": [ { "id": 1, "curve": { "Line": { "a": [0.0, 0.0], "b": [10.0, 0.0] } }, "role": "Standard" } ],
              "next_element": 2,
              "constraints": [ { "id": 1, "kind": { "Horizontal": { "line": { "geom": { "Element": 1 }, "part": "Curve" } } }, "label": null } ],
              "next_constraint": 2 } } }
        ],
        "next_id": 4,
        "counters": { "Sketch": 1 }
      }
    }"#;

#[test]
fn arcs_and_points_round_trip() {
    let mut doc = Document::from_json(LINE).unwrap();
    let sketch = doc.sketch_mut(FeatureId(2)).unwrap();
    let arc = SketchEntity::Arc {
        center: DVec2::new(1.0, 2.0),
        start: DVec2::new(6.0, 2.0),
        end: DVec2::new(1.0, 7.0),
    };
    let point = SketchEntity::Point {
        p: DVec2::new(-3.5, 0.25),
    };
    let (a, p) = (sketch.add(arc.clone()), sketch.add(point.clone()));
    let text = doc.to_json();
    let back = Document::from_json(&text).unwrap();
    let sketch = back.sketch(FeatureId(2)).unwrap();
    assert_eq!(sketch.element(a).unwrap().curve, arc);
    assert_eq!(sketch.element(p).unwrap().curve, point);
}

// ---- identity and unknown fields (docs/format/kpart.md) --------------------

/// A file with members this version does not know, at every level it keeps.
const FUTURE: &str = r#"{
      "format": "kpart",
      "version": 1,
      "id": "11111111-2222-4333-8444-555555555555",
      "vault": { "state": "released", "rev": 7 },
      "document": {
        "name": "future",
        "lifecycle": "frozen",
        "features": [
          { "id": 1, "name": "xy plane", "hidden": false, "tag": ["a", "b"],
            "kind": { "Plane": { "origin": [0.0, 0.0, 0.0], "x": [1.0, 0.0, 0.0], "y": [0.0, 1.0, 0.0] } } },
          { "id": 3, "name": "PartBody", "hidden": false, "kind": "Body" },
          { "id": 2, "name": "Sketch.1", "hidden": false,
            "kind": { "Sketch": { "support": { "Plane": 1 },
              "elements": [ { "id": 1, "curve": { "Line": { "a": [0.0, 0.0], "b": [10.0, 0.0] } }, "role": "Standard" } ],
              "next_element": 2,
              "constraints": [ { "id": 1, "kind": { "Horizontal": { "line": { "geom": { "Element": 1 }, "part": "Curve" } } }, "label": null, "note": "keep me" } ],
              "next_constraint": 2,
              "solver_hint": 3 } } }
        ],
        "next_id": 4,
        "counters": { "Sketch": 1 }
      }
    }"#;

fn text_of(doc: &Document) -> Value {
    serde_json::from_str(&doc.to_json_at(None)).unwrap()
}

#[test]
fn unknown_fields_survive_open_edit_save_at_every_promised_level() {
    let mut doc = Document::from_json(FUTURE).unwrap();
    // An edit: a new feature and a changed name.
    doc.checkpoint();
    doc.feature_mut(FeatureId(2)).unwrap().name = "Renamed".into();
    doc.add("Sketch", FeatureKind::Body);
    let out = text_of(&doc);
    assert_eq!(
        out["vault"],
        serde_json::json!({ "state": "released", "rev": 7 })
    );
    assert_eq!(out["document"]["lifecycle"], "frozen");
    assert_eq!(
        out["document"]["features"][0]["tag"],
        serde_json::json!(["a", "b"])
    );
    let sketch = &out["document"]["features"][2]["kind"]["Sketch"];
    assert_eq!(sketch["solver_hint"], 3);
    assert_eq!(sketch["constraints"][0]["note"], "keep me");
    assert_eq!(out["document"]["features"][2]["name"], "Renamed");
    // Written again and read again they are still there.
    let again = Document::from_json(&doc.to_json_at(None)).unwrap();
    assert_eq!(again.state, doc.state);
    assert_eq!(again.meta.extra, doc.meta.extra);
}

#[test]
fn unknown_fields_are_part_of_undo_snapshots() {
    let mut doc = Document::from_json(FUTURE).unwrap();
    doc.checkpoint();
    doc.state
        .extra
        .insert("lifecycle".into(), "released".into());
    doc.feature_mut(FeatureId(1)).unwrap().extra.clear();
    assert!(doc.undo());
    assert_eq!(doc.state.extra["lifecycle"], "frozen");
    assert_eq!(doc.feature(FeatureId(1)).unwrap().extra["tag"][1], "b");
    assert!(!doc.is_modified());
    assert!(doc.redo());
    assert_eq!(doc.state.extra["lifecycle"], "released");
}

#[test]
fn a_new_document_has_an_id_and_save_keeps_it() {
    let doc = Document::new();
    assert_eq!(doc.meta.id.len(), 36);
    assert_ne!(doc.meta.id, Document::new().meta.id);
    let back = Document::from_json(&doc.to_json_at(Some("2026-11-17T10:00:00Z"))).unwrap();
    assert_eq!(back.meta.id, doc.meta.id);
    assert_eq!(back.meta.modified.as_deref(), Some("2026-11-17T10:00:00Z"));
    assert_eq!(
        back.meta.written_by,
        Some(crate::identity::WrittenBy::this_build())
    );
    // Written again unchanged: the id never changes.
    let twice = Document::from_json(&back.to_json_at(None)).unwrap();
    assert_eq!(twice.meta.id, doc.meta.id);
    assert_eq!(twice.meta.modified.as_deref(), Some("2026-11-17T10:00:00Z"));
}

#[test]
fn a_file_without_an_id_gets_one_on_open_and_keeps_it() {
    let doc = Document::from_json(LINE).unwrap();
    assert!(!doc.meta.id.is_empty());
    assert!(!doc.is_modified(), "an id is not a modification");
    let saved = doc.to_json_at(None);
    let again = Document::from_json(&saved).unwrap();
    assert_eq!(again.meta.id, doc.meta.id);
    // Two opens of the same text are two different documents.
    assert_ne!(Document::from_json(LINE).unwrap().meta.id, doc.meta.id);
}

#[test]
fn a_file_with_an_id_keeps_the_one_it_has() {
    let doc = Document::from_json(FUTURE).unwrap();
    assert_eq!(doc.meta.id, "11111111-2222-4333-8444-555555555555");
}

#[test]
fn a_copy_gets_a_new_id_and_remembers_its_origin() {
    let doc = Document::new();
    let copy = doc.meta.as_copy();
    assert_ne!(copy.id, doc.meta.id);
    assert_eq!(copy.origin.as_deref(), Some(doc.meta.id.as_str()));
    assert_eq!(copy.extra, doc.meta.extra);
}

#[test]
fn revision_and_properties_are_kept_and_never_interpreted() {
    let mut doc = Document::new();
    doc.meta.revision = Some(serde_json::json!({ "label": "C", "future_field": [1, 2] }));
    doc.state.properties.part_number = Some("X-1".into());
    doc.state.properties.custom.insert("k".into(), "v".into());
    let back = Document::from_json(&doc.to_json_at(None)).unwrap();
    assert_eq!(back.meta.revision, doc.meta.revision);
    assert_eq!(back.state.properties, doc.state.properties);
    // Without properties the member is not written at all.
    assert!(text_of(&Document::new())["document"]["properties"].is_null());
}

#[test]
fn files_of_another_version_or_format_are_refused_not_misread() {
    let text = Document::new().to_json_at(None);
    let newer = text.replace(
        &format!("\"version\": {FORMAT_VERSION}"),
        &format!("\"version\": {}", FORMAT_VERSION + 1),
    );
    assert_eq!(Document::from_json(&newer).err(), Some("err_file_version"));
    let other = text.replace("\"kpart\"", "\"other\"");
    assert_eq!(Document::from_json(&other).err(), Some("err_file_format"));
}

/// Undo keeps the last [`UNDO_LIMIT`] steps; depths taken before the
/// oldest went still name the same steps; a product is shared by the
/// steps until one changes it.
#[test]
fn undo_keeps_a_bounded_history_and_shares_heavy_parts() {
    let n = |d: &Document| d.state.extra.get("n").and_then(|v| v.as_u64());
    let mut doc = Document::new();
    for i in 0..UNDO_LIMIT as u64 + 50 {
        doc.checkpoint();
        doc.state.extra.insert("n".into(), i.into());
    }
    assert_eq!(doc.undo_steps(), UNDO_LIMIT);
    assert_eq!(doc.undo_depth(), UNDO_LIMIT + 50);
    doc.roll_back_to(240);
    assert_eq!(n(&doc), Some(239));
    assert_eq!(doc.undo_depth(), 240);
    doc.checkpoint();
    doc.state.extra.insert("n".into(), 1000.into());
    doc.checkpoint();
    doc.state.extra.insert("n".into(), 1001.into());
    doc.fold_undo_since(240);
    assert_eq!(doc.undo_depth(), 241);
    assert!(doc.undo());
    assert_eq!(n(&doc), Some(239), "the folded steps undo as one");
    let mut undone = 0;
    while doc.undo() {
        undone += 1;
    }
    assert_eq!(undone, 240 - 50);
    assert_eq!(n(&doc), Some(49), "the oldest step kept");
    // A depth older than every step kept: as far back as there is.
    let mut doc = Document::new();
    for i in 0..UNDO_LIMIT as u64 + 5 {
        doc.checkpoint();
        doc.state.extra.insert("n".into(), i.into());
    }
    doc.roll_back_to(2);
    assert_eq!(n(&doc), Some(4));
    assert_eq!(doc.undo_steps(), 0);

    let mut doc = Document::new_product("Product1".into());
    doc.checkpoint();
    let shared = |d: &Document| {
        crate::shared::Shared::ptr_eq(
            d.state.product.as_ref().unwrap(),
            d.undo.last().unwrap().product.as_ref().unwrap(),
        )
    };
    assert!(shared(&doc), "a step does not copy the product");
    assert!(!doc.is_modified());
    doc.product_mut()
        .unwrap()
        .extra
        .insert("note".into(), "changed".into());
    assert!(!shared(&doc), "changed: copied");
    assert!(doc.is_modified());
    assert!(doc.undo());
    assert!(doc.product().unwrap().extra.is_empty());
    assert!(!doc.is_modified());
}
