// SPDX-License-Identifier: AGPL-3.0-or-later
//! Saving over a file somebody else has changed (docs/design/workspace.md,
//! "Saving over somebody else's change"): it asks, and each answer does what
//! it says.

use crate::common::products::{circle, pad, shaft, Disk};
use crate::session::{Answer, Session};
use crate::workspace::Workspace;
use glam::DVec2;

const PLACE: &str = "/work/Block.kpart";
const OTHER: &str = "/work/Mine.kpart";

fn change(s: &mut Session, radius: f64) {
    pad(s, true, circle(DVec2::ZERO, radius), 3.0);
}

/// A part saved at `PLACE`, changed here and by somebody else; the text of
/// the other state.
fn both_changed(disk: &mut Disk) -> (Workspace, String) {
    let mut ws = Workspace::empty();
    ws.new_document();
    shaft(&mut ws);
    disk.save_as.push(PLACE.into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    let mut other = Session::new();
    assert!(other.opened(&disk.files[PLACE], Some(PLACE.into())));
    change(&mut other, 2.0);
    let theirs = other.document_text();
    disk.files.insert(PLACE.into(), theirs.clone());
    change(&mut ws, 1.0);
    (ws, theirs)
}

fn save(ws: &mut Workspace, disk: &mut Disk) {
    assert!(ws.run("save"));
    disk.serve(ws);
}

fn answer(ws: &mut Workspace, disk: &mut Disk, answer: Answer) {
    assert!(ws.answers().iter().any(|a| a.0 == answer));
    ws.answer(answer);
    disk.serve(ws);
    assert_eq!(ws.confirm, None);
}

#[test]
fn a_save_over_somebody_elses_change_asks_and_writes_nothing() {
    let mut disk = Disk::new();
    let (mut ws, theirs) = both_changed(&mut disk);
    save(&mut ws, &mut disk);
    let (title, text) = ws.question().expect("a question");
    assert!(
        title.contains("Changed") && text.contains("Block"),
        "{text}"
    );
    assert_eq!(disk.files[PLACE], theirs);
    answer(&mut ws, &mut disk, Answer::Cancel);
    assert_eq!(disk.files[PLACE], theirs);
    assert!(ws.cx.doc.is_modified());
    // It was not settled: the next save asks again.
    save(&mut ws, &mut disk);
    assert!(ws.question().is_some());
}

#[test]
fn saving_all_the_same_writes_over_the_state_it_asked_about_only() {
    let mut disk = Disk::new();
    let (mut ws, theirs) = both_changed(&mut disk);
    save(&mut ws, &mut disk);
    // Changed once more while the question was open.
    let mut again = Session::new();
    assert!(again.opened(&theirs, Some(PLACE.into())));
    change(&mut again, 4.0);
    let newer = again.document_text();
    disk.files.insert(PLACE.into(), newer.clone());
    ws.answer(Answer::Yes);
    disk.serve(&mut ws);
    assert!(ws.question().is_some(), "that state was never shown");
    assert_eq!(disk.files[PLACE], newer);
    answer(&mut ws, &mut disk, Answer::Yes);
    assert_eq!(disk.files[PLACE], ws.document_text());
    assert!(!ws.cx.doc.is_modified());
    // And from then on it saves as ever.
    change(&mut ws, 0.5);
    save(&mut ws, &mut disk);
    assert_eq!(ws.confirm, None);
    assert_eq!(disk.files[PLACE], ws.document_text());
}

#[test]
fn another_name_leaves_the_file_alone() {
    let mut disk = Disk::new();
    let (mut ws, theirs) = both_changed(&mut disk);
    save(&mut ws, &mut disk);
    disk.save_as.push(OTHER.into());
    answer(&mut ws, &mut disk, Answer::OtherName);
    assert_eq!(disk.files[PLACE], theirs);
    assert_eq!(ws.location.as_deref(), Some(OTHER));
    assert!(disk.files.contains_key(OTHER) && !ws.cx.doc.is_modified());
}

#[test]
fn opening_theirs_keeps_the_own_document_beside_it() {
    let mut disk = Disk::new();
    let (mut ws, theirs) = both_changed(&mut disk);
    let own = ws.active_document().unwrap();
    let (state, id) = (ws.cx.doc.state.clone(), ws.cx.doc.meta.id.clone());
    save(&mut ws, &mut disk);
    answer(&mut ws, &mut disk, Answer::Theirs);
    assert_eq!(disk.files[PLACE], theirs);
    assert_eq!(ws.location.as_deref(), Some(PLACE));
    assert_ne!(ws.active_document(), Some(own));
    assert_eq!(ws.cx.doc.meta.id, id);
    assert!(!ws.cx.doc.is_modified());
    let kept = ws.document(own).unwrap();
    assert_eq!(kept.location, None);
    assert_eq!(kept.cx.doc.state, state);
    assert_ne!(kept.cx.doc.meta.id, id, "two documents, two identities");
    assert!(kept.cx.doc.is_modified(), "closing it asks");
}

/// Close and Exit wait for the save; one that was not done closes nothing.
#[test]
fn a_document_whose_save_was_refused_is_not_closed() {
    let mut disk = Disk::new();
    let (mut ws, theirs) = both_changed(&mut disk);
    let own = ws.active_document();
    assert!(ws.run("exit"));
    ws.answer(Answer::Yes);
    disk.serve(&mut ws);
    assert!(ws.question().is_some());
    answer(&mut ws, &mut disk, Answer::Cancel);
    assert_eq!(ws.active_document(), own);
    assert!(!ws.quit);
    // Saved all the same, the Close goes on.
    assert!(ws.run("close"));
    ws.answer(Answer::Yes);
    disk.serve(&mut ws);
    assert_eq!(disk.files[PLACE], theirs);
    ws.answer(Answer::Yes);
    disk.serve(&mut ws);
    assert_ne!(disk.files[PLACE], theirs);
}

#[test]
fn a_file_that_holds_the_same_or_is_gone_is_saved_without_a_question() {
    let mut disk = Disk::new();
    let (mut ws, _) = both_changed(&mut disk);
    disk.files.remove(PLACE);
    save(&mut ws, &mut disk);
    assert_eq!(ws.confirm, None);
    // Written again by somebody else without a change.
    let spaced = format!("{}\n\n", disk.files[PLACE]);
    disk.files.insert(PLACE.into(), spaced);
    change(&mut ws, 0.7);
    save(&mut ws, &mut disk);
    assert_eq!(ws.confirm, None);
}

#[test]
fn a_file_that_holds_no_document_is_not_opened() {
    let mut disk = Disk::new();
    let (mut ws, _) = both_changed(&mut disk);
    disk.files.insert(PLACE.into(), "notes".into());
    let own = ws.active_document();
    save(&mut ws, &mut disk);
    answer(&mut ws, &mut disk, Answer::Theirs);
    assert_eq!(ws.notice, Some("err_file_changed_damaged"));
    assert_eq!(ws.active_document(), own);
    assert_eq!(ws.location.as_deref(), Some(PLACE));
    assert_eq!(disk.files[PLACE], "notes");
}

/// Somebody saved the file with another version of the program: no answer
/// writes over it, and the question names that version.
#[test]
fn a_file_another_version_made_is_not_saved_over_all_the_same() {
    let mut disk = Disk::new();
    let (mut ws, theirs) = both_changed(&mut disk);
    let mut file: serde_json::Value = serde_json::from_str(&theirs).unwrap();
    file["version"] = 99.into();
    file["written_by"]["version"] = "9.8.7".into();
    let newer = file.to_string();
    disk.files.insert(PLACE.into(), newer.clone());
    save(&mut ws, &mut disk);
    let (_, text) = ws.question().expect("a question");
    assert!(text.contains("Block") && text.contains("9.8.7"), "{text}");
    let answers: Vec<Answer> = ws.answers().iter().map(|a| a.0).collect();
    assert_eq!(answers, [Answer::OtherName, Answer::Cancel]);
    disk.save_as.push(OTHER.into());
    answer(&mut ws, &mut disk, Answer::OtherName);
    assert_eq!(disk.files[PLACE], newer);
    assert_eq!(ws.location.as_deref(), Some(OTHER));

    // Opened, the same file says why not, though its document is open.
    assert!(!ws.opened(&newer, Some(PLACE.into())));
    assert_eq!(ws.notice, Some("err_file_version"));
    assert!(ws.notice_text().unwrap().contains("9.8.7"));
}
