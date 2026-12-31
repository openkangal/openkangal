// SPDX-License-Identifier: AGPL-3.0-or-later
//! Save, open, new and the modified state.

use super::*;

#[test]
fn save_then_open_restores_the_document() {
    let mut s = padded();
    assert!(s.cx.doc.is_modified());
    assert!(s.run("save"));
    assert_eq!(
        s.cx.file_request.take(),
        Some(FileRequest::Save { location: None }),
        "an unnamed document asks where to save"
    );
    let text = s.document_text();
    s.saved("C:\\parts\\bracket.kpart".into());
    assert!(!s.cx.doc.is_modified());
    assert_eq!(s.cx.doc.state.name, "bracket");

    s.run("save");
    assert_eq!(
        s.cx.file_request.take(),
        Some(FileRequest::Save {
            location: Some("C:\\parts\\bracket.kpart".into())
        })
    );

    let mut t = Session::new();
    assert!(t.run("open"));
    assert_eq!(t.cx.file_request.take(), Some(FileRequest::Open));
    assert!(t.opened(&text, Some("/home/u/bracket.kpart".into())));
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    assert!(!t.cx.doc.is_modified());
    assert!((t.cx.build.shapes[0].mesh.volume() - 16000.0).abs() < 1e-6);
    assert_eq!(t.cx.last_view_request(), Some(ViewRequest::FitAll));
}

#[test]
fn new_on_a_modified_document_asks_first() {
    let mut s = padded();
    assert!(s.run("new"));
    assert_eq!(s.confirm, Some("new"));
    s.answer(Answer::Cancel);
    assert_eq!(s.cx.build.shapes.len(), 1, "cancel keeps the document");

    s.run("new");
    s.answer(Answer::Yes);
    assert!(matches!(
        s.cx.file_request.take(),
        Some(FileRequest::Save { .. })
    ));
    s.saved("part.kpart".into());
    assert!(s.cx.build.shapes.is_empty(), "after saving, New proceeds");
    assert_eq!(s.location, None);
    assert_eq!(s.cx.doc.state.name, "Part1");

    let mut s = padded();
    s.run("open");
    s.answer(Answer::Yes);
    s.cx.file_request = None;
    s.file_cancelled();
    s.saved("later.kpart".into());
    assert_eq!(
        s.cx.file_request, None,
        "a cancelled save forgets the pending Open"
    );

    let mut s = padded();
    s.run("new");
    s.answer(Answer::No);
    assert!(s.cx.build.shapes.is_empty());
    assert!(!s.cx.doc.is_modified());

    // Exit asks too, and quits at once when nothing is unsaved.
    assert!(s.run("exit"));
    assert!(s.quit);
    let mut s = padded();
    s.run("exit");
    assert!(!s.quit);
    s.answer(Answer::No);
    assert!(s.quit);
}

#[test]
fn undo_back_to_the_saved_state_is_unmodified() {
    let mut s = padded();
    s.saved("a.kpart".into());
    s.activate(id_of(&s, "Pad.1"));
    s.set_field("f_length", FieldValue::Length(3.0));
    s.ok();
    assert!(s.cx.doc.is_modified());
    s.run("undo");
    assert!(!s.cx.doc.is_modified());
}

#[test]
fn invalid_and_newer_files_are_refused_with_a_notice() {
    let mut s = padded();
    assert!(!s.opened("not json", None));
    assert_eq!(s.notice, Some("err_file_format"));
    s.dismiss_notice();
    assert!(!s.opened(r#"{"format":"other","version":1,"document":{}}"#, None));
    assert_eq!(s.notice, Some("err_file_format"));
    let current = format!("\"version\": {}", crate::doc::FORMAT_VERSION);
    let newer = s.document_text().replacen(&current, "\"version\": 999", 1);
    assert!(!s.opened(&newer, None));
    assert_eq!(s.notice, Some("err_file_version"));
    // By the program that made it.
    let maker = format!("OpenKangal {}", crate::version::NUMBER);
    let said = s.notice_text().unwrap();
    assert!(said.contains(&maker) && !said.contains("{}"), "{said}");
    assert_eq!(s.cx.build.shapes.len(), 1, "the open document is untouched");
}
