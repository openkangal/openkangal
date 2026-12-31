// SPDX-License-Identifier: AGPL-3.0-or-later
//! Our own files, damaged at random, through their readers: each opens or is
//! refused, without a panic, without end or an abort. Ignored: it takes
//! minutes. `cargo test -p kangal-commands --test general damaged_ -- --ignored`

#[path = "../../../kangal-exchange/src/import/random_damage.rs"]
mod random_damage;

use crate::common::products::{bracket, insert, instances, saved_parts, Disk};
use crate::doc::Document;
use crate::session::Session;
use crate::workspace::Workspace;
use random_damage::{read_damaged, rounds};

fn text_of(make: fn(&mut Session)) -> String {
    let mut s = Session::new();
    make(&mut s);
    s.document_text()
}

/// A product of saved parts.
fn product() -> String {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    ws.run("new_product");
    let top = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bracket.kpart", "/work/parts/Shaft.kpart"],
    );
    assert_eq!(instances(&ws, top).len(), 2);
    ws.document_text()
}

fn as_text(bytes: &[u8], read: impl FnOnce(&str)) {
    if let Ok(text) = std::str::from_utf8(bytes) {
        read(text);
    }
}

#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_documents_are_read_or_refused() {
    let read = |b: &[u8]| as_text(b, |t| drop(Document::read(t)));
    let part = text_of(bracket);
    read_damaged("bracket.kpart", part.as_bytes(), rounds(6000), read);
    read_damaged("top.kproduct", product().as_bytes(), rounds(6000), read);
    for command in ["new_drawing", "new_analysis", "new_design_graph"] {
        let mut ws = Workspace::new();
        ws.run(command);
        let text = ws.document_text();
        read_damaged(command, text.as_bytes(), rounds(4000), read);
    }
}

/// Opened as the window does, with everything computed.
#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_parts_are_computed_or_say_why_not() {
    let part = text_of(bracket);
    read_damaged("opened.kpart", part.as_bytes(), rounds(400), |b| {
        as_text(b, |t| {
            let mut s = Session::new();
            if !s.opened(t, Some("/work/a.kpart".into())) {
                assert!(s.notice_text().is_some_and(|n| !n.is_empty()));
            }
        });
    });
}

#[test]
#[ignore = "minutes: run by hand after a change to a reader"]
fn damaged_side_files_are_read_or_refused() {
    let mut s = Session::new();
    bracket(&mut s);
    let journal = s.journal().text();
    read_damaged("a.kjournal", journal.as_bytes(), rounds(4000), |b| {
        as_text(b, |t| drop(crate::journal::Journal::parse(t)));
    });
    let options = crate::options::Options::default().to_json();
    read_damaged("options.json", options.as_bytes(), rounds(4000), |b| {
        as_text(b, |t| drop(crate::options::Options::from_json(t)));
    });
    read_damaged("record", journal.as_bytes(), rounds(4000), |b| {
        as_text(b, |t| drop(crate::recovery::Record::parse(t)));
    });
}
