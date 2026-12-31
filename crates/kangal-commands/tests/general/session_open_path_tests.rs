// SPDX-License-Identifier: AGPL-3.0-or-later
//! A file saved over while its document is open (docs/design/workspace.md,
//! "The file is what counts"): opening or linking by its path gets what is on
//! the disk, and says so.

use crate::command::FileRequest;
use crate::common::products::{bolt, bracket, circle, pad, saved_parts, shaft, Disk};
use crate::product;
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec2;

const PLACE: &str = "/work/Block.kpart";

/// The text and the id of a part made by `make`.
fn made(make: fn(&mut Session)) -> (String, String) {
    let mut s = Session::new();
    make(&mut s);
    (s.document_text(), s.cx.doc.meta.id.clone())
}

/// The part in `text` with one feature more, saved by another program.
fn edited(text: &str) -> String {
    let mut s = Session::new();
    assert!(s.opened(text, Some(PLACE.into())));
    pad(&mut s, true, circle(DVec2::ZERO, 2.0), 3.0);
    s.document_text()
}

fn opened(text: &str) -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.opened(text, Some(PLACE.into())));
    ws
}

#[test]
fn another_document_saved_over_the_file_of_an_open_one_is_opened() {
    let ((old, old_id), (new, new_id)) = (made(shaft), made(bracket));
    let mut ws = opened(&old);
    let first = ws.active_document().unwrap();
    assert!(ws.opened(&new, Some(PLACE.into())));
    assert_eq!(ws.cx.doc.meta.id, new_id);
    assert_eq!(ws.location.as_deref(), Some(PLACE));
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("no file any more"), "{said}");
    // The old one is not lost, and nothing takes it for the file.
    let kept = ws.document(first).unwrap();
    assert_eq!(kept.cx.doc.meta.id, old_id);
    assert_eq!(kept.location, None);
    assert!(kept.cx.doc.is_modified(), "closing it asks");

    // A new analysis is of the part on the disk.
    ws.new_analysis();
    let part = ws.cx.doc.analysis().unwrap().document.clone().unwrap();
    assert_eq!(part.id, new_id);
}

#[test]
fn a_newer_state_on_the_disk_is_read_again() {
    let (old, id) = made(shaft);
    let new = edited(&old);
    let mut ws = opened(&old);
    let first = ws.active_document();
    let features = ws.cx.doc.state.features.len();
    ws.new_document();
    // The file as it was: the open document, not read again.
    assert!(ws.opened(&old, Some(PLACE.into())));
    assert_eq!(ws.active_document(), first);
    assert_eq!(ws.status_text, None);

    assert!(ws.opened(&new, Some(PLACE.into())));
    assert_eq!(ws.active_document(), first);
    assert_eq!(ws.cx.doc.meta.id, id);
    assert!(ws.cx.doc.state.features.len() > features);
    assert!(!ws.cx.doc.is_modified());
    let said = ws.status_text.clone().unwrap_or_default();
    assert!(said.contains("read again"), "{said}");
}

#[test]
fn changes_not_saved_are_never_lost_to_a_newer_file() {
    let (old, _) = made(shaft);
    let new = edited(&old);
    let mut ws = opened(&old);
    pad(&mut ws, true, circle(DVec2::ZERO, 1.0), 9.0);
    let mine = ws.cx.doc.state.clone();
    // The file as it was read: the open document with its changes.
    assert!(ws.opened(&old, Some(PLACE.into())));
    assert_eq!(ws.notice, None);
    // Changed: refused, with the reason.
    assert!(!ws.opened(&new, Some(PLACE.into())));
    assert_eq!(ws.notice, Some("err_file_changed"));
    assert_eq!(ws.cx.doc.state, mine);
    assert_eq!(ws.documents().len(), 1);
}

#[test]
fn a_document_saved_over_another_open_one_takes_its_place() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let place = "/work/parts/Bracket.kpart";
    let bracket = ws.find_location(place).unwrap();
    let active = ws.active_document();
    disk.save_as.push(place.into());
    assert!(ws.run("save_as"));
    disk.serve(&mut ws);
    assert_eq!(ws.find_location(place), active);
    assert_eq!(ws.document(bracket).unwrap().location, None);
    // Opened from there again: the one saved last, nothing read anew.
    let text = disk.files[place].clone();
    assert!(ws.opened(&text, Some(place.into())));
    assert_eq!(ws.active_document(), active);
    assert_eq!(ws.documents().len(), 3);
}

#[test]
fn a_component_chosen_by_its_file_is_the_document_in_the_file() {
    let ((old, _), (new, new_id)) = (made(shaft), made(bolt));
    let mut ws = opened(&old);
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    ws.click(product::root_item(), false);
    assert!(ws.run("asm_existing_component"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    assert_eq!(ws.component_files(vec![(new, Some(PLACE.into()))]), 1);
    let part = ws.components(top)[0].document.unwrap();
    assert_eq!(ws.document(part).unwrap().cx.doc.meta.id, new_id);
}
