// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Properties and the identity of a document through New, Save, Save As
//! and Open, driven like a user.

use crate::command::FieldValue;
use crate::common::plates::pad_of;
use crate::session::Session;
use serde_json::Value;

fn text(s: &Session, key: &str) -> String {
    let fields = s.dialog().expect("the Properties dialog is open");
    let field = fields
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"));
    match field.value {
        // Read-only rows are Text; the part number is editable (Edit).
        FieldValue::Text | FieldValue::Edit => s.field_text(key),
        other => panic!("{key} is {other:?}"),
    }
}

fn count(s: &Session, key: &str) -> usize {
    match s
        .dialog()
        .unwrap()
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
    {
        Some(FieldValue::Count(n)) => n,
        other => panic!("{key}: {other:?}"),
    }
}

fn id_in(text: &str) -> String {
    let file: Value = serde_json::from_str(text).unwrap();
    file["id"].as_str().unwrap().to_owned()
}

#[test]
fn properties_shows_the_document_read_only() {
    let mut s = Session::new();
    pad_of(&mut s, 10.0, 5.0, 4.0, None);
    s.cx.doc.state.properties.part_number = Some("P-7".into());
    let modified = s.cx.doc.is_modified();
    let can_undo = s.cx.doc.can_undo();
    assert!(s.run("properties"));
    assert_eq!(s.active_id(), Some("properties"));
    assert!(s.request().dialog);
    assert_eq!(text(&s, "f_prop_file"), "-");
    assert_eq!(
        text(&s, "f_prop_format"),
        format!("kpart, version {}", crate::doc::FORMAT_VERSION)
    );
    assert_eq!(text(&s, "f_prop_id"), s.cx.doc.meta.id);
    assert_eq!(text(&s, "f_prop_part_number"), "P-7");
    assert_eq!(text(&s, "f_prop_material"), "-");
    assert_eq!(count(&s, "f_prop_features"), 1);
    assert_eq!(count(&s, "f_prop_sketches"), 1);
    assert_eq!(count(&s, "f_prop_solids"), 1);
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.is_modified(), modified, "read only");
    assert_eq!(
        s.cx.doc.can_undo(),
        can_undo,
        "nothing was added to the history"
    );
    // Cancel closes it too.
    assert!(s.run("properties"));
    s.cancel();
    assert_eq!(s.active_id(), None);
}

#[test]
fn properties_names_the_file_and_the_program_after_a_save() {
    let mut s = Session::new();
    let before = s.cx.doc.meta.id.clone();
    s.saved("C:\\work\\bracket.kpart".into());
    assert!(s.run("properties"));
    assert_eq!(text(&s, "f_prop_file"), "bracket.kpart");
    assert_eq!(text(&s, "f_prop_name"), "bracket");
    assert_eq!(
        text(&s, "f_prop_written_by"),
        crate::version::display_name()
    );
    assert_eq!(text(&s, "f_prop_id"), before);
}

#[test]
fn save_and_save_as_keep_the_id_and_new_makes_another() {
    let mut s = Session::new();
    let id = s.cx.doc.meta.id.clone();
    assert_eq!(id_in(&s.document_text()), id);
    s.saved("/tmp/a.kpart".into());
    assert_eq!(id_in(&s.document_text()), id, "Save");
    s.saved("/tmp/elsewhere/b.kpart".into());
    assert_eq!(id_in(&s.document_text()), id, "Save As");
    // Reopening the saved text is the same document.
    let saved = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&saved, Some("/tmp/b.kpart".into())));
    assert_eq!(t.cx.doc.meta.id, id);
    // New is another document.
    assert!(t.run("new"));
    assert_ne!(t.cx.doc.meta.id, id);
}

#[test]
fn a_file_without_an_id_gets_one_and_keeps_it_through_saves() {
    let bare = r#"{"format":"kpart","version":1,"document":{"name":"bare","features":[],"next_id":1,"counters":{}}}"#;
    let mut s = Session::new();
    assert!(s.opened(bare, Some("bare.kpart".into())));
    let id = s.cx.doc.meta.id.clone();
    assert_eq!(id.len(), 36);
    assert!(!s.cx.doc.is_modified());
    assert_eq!(id_in(&s.document_text()), id);
    s.saved("bare.kpart".into());
    assert_eq!(id_in(&s.document_text()), id);
}
