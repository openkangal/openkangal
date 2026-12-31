// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `drawing_export` with the built-in modules installed.

use crate::command::FileRequest;
use crate::drawing_export::*;
use crate::session::Session;

#[test]
fn drawing_exports_are_hidden_and_do_nothing_without_a_drawing() {
    let mut s = Session::new();
    for id in &DRAWING_EXPORTS[1..] {
        assert!(!s.menu_shown(id));
        assert!(!s.run(id));
        assert!(s.cx.file_request.is_none());
    }
    assert!(s.menu_shown("save"));
}

#[test]
fn a_view_of_the_model_is_printed_and_kept_as_a_picture() {
    let mut s = Session::new();
    for (id, on_paper) in [("drawing_print", true), ("view_picture", false)] {
        assert!(s.run(id), "{:?}", s.error);
        let Some(FileRequest::Picture { print, .. }) = s.cx.file_request.take() else {
            panic!("{id}: no picture asked for");
        };
        assert_eq!(print, on_paper);
    }
    s.cx.doc = crate::doc::Document::new_drawing("Bracket".into());
    assert!(!s.run("view_picture"), "a drawing is exported");
}

#[test]
fn print_hands_the_pages_over() {
    let mut s = Session::new();
    s.cx.doc = crate::doc::Document::new_drawing("Bracket".into());
    assert!(s.menu_shown("drawing_print"));
    assert!(s.run("drawing_print"), "{:?}", s.error);
    let Some(FileRequest::Print { bytes, .. }) = s.cx.file_request.take() else {
        panic!("nothing to print");
    };
    assert!(bytes.starts_with(b"%PDF"));
}
