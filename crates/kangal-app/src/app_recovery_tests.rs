// SPDX-License-Identifier: AGPL-3.0-or-later
//! GUI tests of recovery after a crash (docs/design/recovery.md): the
//! start-up dialog and what its three buttons do, the records written as the
//! session goes, and the backup flag of a save. The stores are in memory: no
//! test touches the user's folder.

use super::tests::{harness, harness_app, harness_with};
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_core::command::FieldValue;
use kangal_core::recovery::{MemoryRecoveryStore, RecoveryStore};
use kangal_core::workspace::Workspace;
use kangal_core::DVec2;

const LOCATION: &str = "C:\\parts\\bracket.kpart";

fn pad(ws: &mut Workspace, width: f64) {
    assert!(ws.run("sketch"));
    let xy = ws.cx.doc.state.features[0].id;
    ws.click(xy, false);
    assert!(ws.run("rectangle"));
    ws.point(DVec2::new(0.0, 0.0), 0.0);
    ws.point(DVec2::new(width, 20.0), 0.0);
    assert!(ws.run("exit_sketch"));
    assert!(ws.run("pad"));
    ws.set_field("f_length", FieldValue::Length(10.0));
    ws.ok();
    assert!(ws.error.is_none());
}

/// A store with a drawing and a part to recover, and two records no document
/// can be made of: one whose name can still be read and one of a newer
/// program.
pub(super) fn mixed_store() -> MemoryRecoveryStore {
    use kangal_core::recovery::{DocKind, Record};
    kangal_core::platform::use_system_clock();
    let ago = |minutes: u64| {
        let now = kangal_core::platform::now_secs().expect("a clock");
        Some(now - 60 * minutes)
    };
    let part = Record {
        key: String::new(),
        document: "part".into(),
        name: "Housing of the front bearing with its oil channels, second try".into(),
        location: Some("C:\\projects\\turbine\\front\\housing.kpart".into()),
        file: None,
        kind: DocKind::Part,
        snapshot: None,
        steps: vec![kangal_core::journal::Step::ClickEmpty; 12],
        last_at: ago(5),
        damaged: false,
    };
    let drawing = Record {
        document: "drawing".into(),
        name: "Drawing2".into(),
        location: None,
        kind: DocKind::Drawing,
        steps: Vec::new(),
        last_at: ago(130),
        ..part.clone()
    };
    let mut store = MemoryRecoveryStore::default();
    let newer = r#"{"openkangal_recovery":99,"name":"Bracket"}"#;
    let cut = r#"{"openkangal_recovery":1,"kind":"part","document":"x","name":"Shaft","loca"#;
    for (key, text) in [
        ("part", part.text().as_str()),
        ("drawing", drawing.text().as_str()),
        ("2cb0a6d4-4a4e-4a63-9f7e-0b6f7a1f3c11", newer),
        ("91d2ce05-02ad-4c0e-8f3d-5d1c1c1d2f22", cut),
    ] {
        store.write(key, text).unwrap();
    }
    store
}

/// How many documents have a record. A window writes the view of each beside
/// it, a text of its own.
fn kept(store: &MemoryRecoveryStore) -> usize {
    kangal_core::recovery::records(store).len()
}

/// The store a crashed run left: a part that was stored as `LOCATION` and
/// then got another pad, and a part that was never stored.
pub(super) fn crashed_store() -> MemoryRecoveryStore {
    let mut ws = Workspace::new();
    pad(&mut ws, 40.0);
    ws.saved(LOCATION.into());
    pad(&mut ws, 30.0);
    ws.new_document();
    pad(&mut ws, 20.0);
    let store = MemoryRecoveryStore::default();
    let mut keeper = kangal_core::recovery::Keeper::new(Box::new(store.clone()));
    assert!(keeper.sync(&ws).problems.is_empty());
    assert_eq!(kept(&store), 2);
    store
}

/// A window that starts with `store` as its recovery store.
pub(super) fn restarted(store: &MemoryRecoveryStore) -> Harness<'static, App> {
    let app = App::with_files(Box::new(MemoryFiles::default()))
        .with_recovery(Some(Box::new(store.clone())));
    harness_app(app, egui::vec2(1280.0, 800.0))
}

#[test]
fn starting_with_records_asks_what_to_do_with_them() {
    let store = crashed_store();
    let h = restarted(&store);
    h.get_by_label("The last session ended unexpectedly");
    h.get_by_label("bracket");
    h.get_by_label_contains("Part2");
    h.get_by_label_contains(LOCATION);
    h.get_by_label_contains("never saved");
    h.get_by_label("Recover");
    h.get_by_label("Discard");
    h.get_by_label("Later");
    // Nothing happened to the records or the documents yet.
    assert_eq!(kept(&store), 2);
    assert_eq!(h.state().session.documents().len(), 1);
}

#[test]
fn recover_opens_the_documents_modified_with_their_location() {
    let store = crashed_store();
    let mut h = restarted(&store);
    h.get_by_label("Recover").click();
    h.run_steps(5);
    assert!(h.query_by_label("Recover").is_none(), "the dialog is gone");
    let docs = h.state().session.documents();
    assert_eq!(docs.len(), 3, "the new part and the two recovered ones");
    let bracket = docs.iter().find(|d| d.name == "bracket").expect("bracket");
    assert_eq!(bracket.location.as_deref(), Some(LOCATION));
    assert!(bracket.modified);
    let other = docs.iter().find(|d| d.name == "Part2").expect("Part2");
    assert_eq!(other.location, None);
    assert!(other.modified);
    // Both pads of the stored part are back; nothing was written anywhere.
    let s = h.state().session.document(bracket.id).unwrap();
    assert_eq!(s.cx.build.shapes.len(), 1);
    assert!(
        !s.cx.doc.can_undo(),
        "the history starts at the recovered state"
    );
    // They are the records of the documents now: written again, not lost.
    assert_eq!(kept(&store), 2);
    // The status line says so.
    assert_eq!(
        h.state().session.macro_message().map(|m| m.0),
        Some("Recovered 2 document(s)".to_owned())
    );
}

#[test]
fn a_recovered_document_is_saved_over_its_original_and_its_record_goes() {
    let store = crashed_store();
    let files = MemoryFiles::default();
    let app = App::with_files(Box::new(files.clone())).with_recovery(Some(Box::new(store.clone())));
    let mut h = harness_app(app, egui::vec2(1280.0, 800.0));
    h.get_by_label("Recover").click();
    h.run_steps(5);
    let id = h
        .state()
        .session
        .documents()
        .iter()
        .find(|d| d.name == "bracket")
        .unwrap()
        .id;
    h.state_mut().session.activate_document(id);
    h.state_mut().session.run("save");
    h.run_steps(5);
    // Save wrote to the original location (the memory file got the text).
    assert!(files.stored.borrow().is_some());
    let docs = h.state().session.documents();
    let bracket = docs.iter().find(|d| d.name == "bracket").unwrap();
    assert!(!bracket.modified);
    assert_eq!(bracket.location.as_deref(), Some(LOCATION));
    // Its record is gone; the other document's stays.
    assert_eq!(kept(&store), 1);
}

#[test]
fn discard_removes_the_records_and_later_keeps_them() {
    let store = crashed_store();
    let mut h = restarted(&store);
    h.get_by_label("Later").click();
    h.run_steps(5);
    assert!(h.query_by_label("Later").is_none());
    assert_eq!(kept(&store), 2, "kept for the next start");
    assert_eq!(h.state().session.documents().len(), 1);
    // The next start asks again.
    let mut h = restarted(&store);
    h.get_by_label("The last session ended unexpectedly");
    h.get_by_label("Discard").click();
    h.run_steps(5);
    assert!(store.list().is_empty());
    assert_eq!(h.state().session.documents().len(), 1);
    // And nothing to ask any more.
    let h = restarted(&store);
    assert!(h
        .query_by_label("The last session ended unexpectedly")
        .is_none());
}

/// What cannot be opened stands in a closed section, and its buttons in one
/// column whatever the names are.
#[test]
fn records_that_cannot_be_opened_are_a_section_of_their_own() {
    let store = mixed_store();
    let mut h = restarted(&store);
    h.get_by_label("Whole document");
    h.get_by_label("12 steps");
    assert!(h.query_by_label("Delete").is_none(), "it is closed");
    h.get_by_label("2 records cannot be opened").click();
    h.run_steps(30);
    h.get_by_label("Bracket");
    // The ribbon has a command of this name too.
    assert_eq!(h.get_all_by_label("Shaft").count(), 2);
    let lefts: Vec<f32> = h
        .get_all_by_label("Delete")
        .map(|b| b.rect().right())
        .collect();
    assert_eq!(lefts.len(), 2);
    assert!((lefts[0] - lefts[1]).abs() < 0.5, "{lefts:?}");
    h.get_by_label("Delete all").click();
    h.run_steps(5);
    assert!(h.query_by_label("Bracket").is_none());
    assert_eq!(store.list(), ["drawing", "part"]);
    h.get_by_label("Recover");
}

#[test]
fn only_the_checked_documents_are_recovered() {
    let store = crashed_store();
    let mut h = restarted(&store);
    // The second record is the new part.
    h.get_by_label_contains("Part2").click();
    h.run_steps(2);
    h.get_by_label("Recover").click();
    h.run_steps(5);
    let docs = h.state().session.documents();
    assert!(docs.iter().any(|d| d.name == "bracket"));
    assert!(!docs.iter().any(|d| d.name == "Part2"));
    // The one left out waits for the next start (the recovered one is
    // written again under its own name, so a second crash finds both).
    assert_eq!(kept(&store), 2);
    let mut keeper = kangal_core::recovery::Keeper::new(Box::new(store.clone()));
    let pending = keeper.pending();
    assert_eq!(pending.len(), 2);
    assert!(pending.iter().any(|r| r.name == "Part2"));
}

#[test]
fn the_session_writes_records_as_it_goes_and_a_normal_exit_removes_them() {
    let store = MemoryRecoveryStore::default();
    let app = App::with_files(Box::new(MemoryFiles::default()))
        .with_recovery(Some(Box::new(store.clone())));
    let mut h = harness_app(app, egui::vec2(1280.0, 800.0));
    assert!(store.list().is_empty(), "an untouched part has no record");
    pad(&mut h.state_mut().session, 40.0);
    h.run_steps(3);
    assert_eq!(kept(&store), 1);
    // The dialog does not come for the records of this run.
    assert!(h.query_by_label("Recover").is_none());
    h.state_mut().session.quit = true;
    h.run_steps(3);
    assert!(store.list().is_empty());
}

/// One frame in which the X of the window was pressed, and what the window was
/// told in it.
fn press_x(h: &mut Harness<'static, App>) -> Vec<egui::ViewportCommand> {
    let root = egui::ViewportId::ROOT;
    let window = h.input_mut().viewports.entry(root).or_default();
    window.events.push(egui::ViewportEvent::Close);
    h.step();
    h.output().viewport_output[&root].commands.clone()
}

/// A window behind others may get no second frame: the X closes it in the one
/// that sees it, and only unsaved work holds it.
#[test]
fn the_x_of_the_window_closes_in_the_same_frame_unless_work_is_unsaved() {
    let stays = egui::ViewportCommand::CancelClose;
    let mut h = harness();
    assert!(!press_x(&mut h).contains(&stays));
    assert!(h.state().session.quit);

    let mut h = harness();
    pad(&mut h.state_mut().session, 40.0);
    h.run_steps(3);
    assert!(press_x(&mut h).contains(&stays));
    assert!(!h.state().session.quit);
    assert!(h.state().session.confirm.is_some(), "it asks first");
}

#[test]
fn the_option_off_writes_nothing() {
    let store = MemoryRecoveryStore::default();
    let app = App::with_files(Box::new(MemoryFiles::default()))
        .with_recovery(Some(Box::new(store.clone())));
    let mut h = harness_app(app, egui::vec2(1280.0, 800.0));
    h.state_mut().session.cx.options.recovery = false;
    pad(&mut h.state_mut().session, 40.0);
    h.run_steps(3);
    assert!(store.list().is_empty());
}

#[test]
fn the_options_dialog_has_the_two_rows() {
    let mut h = harness();
    h.state_mut().session.run("options");
    h.run_steps(3);
    h.get_by_label("Files").click();
    h.run_steps(3);
    h.get_by_label("Write recovery data");
    h.get_by_label("Keep a backup copy when saving");
}

#[test]
fn a_save_asks_for_a_backup_copy_when_the_option_is_on() {
    let files = MemoryFiles::default();
    let mut h = harness_with(files.clone());
    pad(&mut h.state_mut().session, 40.0);
    h.state_mut().session.run("save");
    h.run_steps(3);
    h.state_mut().session.cx.options.backup = false;
    h.state_mut().session.run("save");
    h.run_steps(3);
    assert_eq!(*files.backups.borrow(), [1, 0]);
}

/// An agent answers the question the window shows: the dialog closes, and the
/// records stay.
#[test]
fn an_agents_answer_closes_the_dialog() {
    let store = crashed_store();
    let mut h = restarted(&store);
    let keeper = h.state().recovery_keeper().expect("a keeper");
    let done = keeper.borrow_mut().answer(
        &mut h.state_mut().session,
        kangal_core::recovery_question::Answer::Later,
        None,
    );
    assert!(done.is_ok());
    h.run_steps(3);
    assert!(h
        .query_by_label("The last session ended unexpectedly")
        .is_none());
    assert_eq!(kept(&store), 2);
}

/// The box "All" clears every row, and Recover then opens nothing.
#[test]
fn the_all_box_checks_and_unchecks_every_row() {
    let store = crashed_store();
    let mut h = restarted(&store);
    h.get_by_label("All").click();
    h.run_steps(2);
    h.get_by_label("Recover").click();
    h.run_steps(5);
    assert_eq!(h.state().session.documents().len(), 1);
    assert_eq!(kept(&store), 2);
}
