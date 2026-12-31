// SPDX-License-Identifier: AGPL-3.0-or-later
//! One document in two places (docs/design/large-products.md, "One file, one
//! document"): it is open once, and never two states of it.

use crate::common::products::{circle, pad, shaft, Disk};
use crate::session::{Answer, Session};
use crate::workspace::Workspace;
use glam::DVec2;

const HERE: &str = "/work/Shaft.kpart";
const THERE: &str = "/old/Shaft.kpart";

/// A part saved in `HERE`, and a copy of it in `THERE`.
fn copied() -> (Workspace, Disk) {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    ws.new_document();
    shaft(&mut ws);
    disk.save_as.push(HERE.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    disk.files.insert(THERE.into(), disk.files[HERE].clone());
    (ws, disk)
}

fn change(s: &mut Session, radius: f64) {
    pad(s, true, circle(DVec2::ZERO, radius), 3.0);
}

fn open(ws: &mut Workspace, disk: &Disk, at: &str) {
    assert!(ws.opened(&disk.files[at], Some(at.into())));
}

fn said(ws: &Workspace) -> String {
    ws.status_text.clone().unwrap_or_default()
}

/// The copy in another state than the open document.
fn differing() -> (Workspace, Disk) {
    let (mut ws, mut disk) = copied();
    let mut other = Session::new();
    assert!(other.opened(&disk.files[THERE], Some(THERE.into())));
    change(&mut other, 2.0);
    disk.files.insert(THERE.into(), other.document_text());
    open(&mut ws, &disk, THERE);
    (ws, disk)
}

#[test]
fn a_copy_is_opened_once_and_told_when_it_is_older() {
    let (mut ws, mut disk) = copied();
    open(&mut ws, &disk, THERE);
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.location.as_deref(), Some(HERE));
    assert!(said(&ws).contains(THERE), "{}", said(&ws));
    change(&mut ws, 1.0);
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(said(&ws).contains("older"), "{}", said(&ws));
    assert_ne!(disk.files[HERE], disk.files[THERE]);
}

#[test]
fn a_file_that_changes_along_is_the_same_one() {
    let (mut ws, mut disk) = copied();
    open(&mut ws, &disk, THERE);
    change(&mut ws, 1.0);
    ws.status_text = None;
    ws.looked_at(THERE, Some("what was just saved"));
    assert_eq!(ws.status_text, None);
    // A place that is gone says nothing either.
    disk.files.remove(THERE);
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(!said(&ws).contains("older"));
}

#[test]
fn another_state_asks_which_one_counts() {
    let (mut ws, _) = differing();
    assert_eq!(ws.documents().len(), 1);
    let (_, text) = ws.question().expect("a question");
    assert!(text.contains(HERE) && text.contains(THERE), "{text}");
    ws.answer(Answer::Cancel);
    assert_eq!((ws.confirm, ws.documents().len()), (None, 1));
    assert_eq!(ws.location.as_deref(), Some(HERE));

    let (mut ws, _) = differing();
    let before = ws.cx.doc.state.features.len();
    ws.answer(Answer::Theirs);
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.location.as_deref(), Some(THERE));
    assert!(ws.cx.doc.state.features.len() > before);

    let (mut ws, _) = differing();
    let id = ws.cx.doc.meta.id.clone();
    ws.answer(Answer::OtherName);
    assert_eq!(ws.documents().len(), 2);
    assert_eq!(ws.cx.doc.meta.origin.as_deref(), Some(id.as_str()));
    assert!(ws.cx.doc.meta.id != id && ws.location.is_none());
}

#[test]
fn nothing_done_here_is_lost_when_the_other_file_counts() {
    let (mut ws, disk) = differing();
    ws.answer(Answer::Cancel);
    change(&mut ws, 1.0);
    open(&mut ws, &disk, THERE);
    ws.answer(Answer::Theirs);
    assert_eq!(ws.location.as_deref(), Some(THERE));
    let rows = ws.documents();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|d| d.location.is_none() && d.modified));
}
