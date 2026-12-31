// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recovery records (docs/design/recovery.md): building them from a
//! workspace, writing them step by step, rebuilding a document from one.

use crate::command::FieldValue;
use crate::journal::Step;
use crate::recovery::{
    records, DocKind, MemoryRecoveryStore, Problem, Record, Recovery, RecoveryStore, StoreError,
};
use crate::session::Session;
use crate::workspace::Workspace;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A rectangle on the xy plane, padded `length` mm.
fn pad(s: &mut Session, width: f64, length: f64) {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(width, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
}

fn state_text(s: &Session) -> String {
    serde_json::to_string(&s.cx.doc.state).unwrap()
}

fn sync(r: &mut Recovery, ws: &Workspace, store: &mut MemoryRecoveryStore) {
    let report = r.sync(ws, store, true);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
}

#[test]
fn a_record_restores_an_equal_document_with_its_location() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    // Stored once, then changed again: the snapshot is the stored one.
    let text = ws.document_text();
    assert!(ws.opened(&text, Some("C:\\parts\\bracket.kpart".into())));
    assert!(ws.close_document(1, true).is_ok());
    pad(&mut ws, 20.0, 7.0);
    let before = state_text(&ws);

    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    sync(&mut recovery, &ws, &mut store);
    let all = records(&store);
    assert_eq!(all.len(), 1);
    let record = &all[0];
    assert!(record.snapshot.is_some());
    assert_eq!(record.location.as_deref(), Some("C:\\parts\\bracket.kpart"));
    assert_eq!(record.name, "bracket");
    assert!(record.steps.len() > 8, "{}", record.steps.len());

    // Another run of the program: an empty workspace and the same store.
    let mut ws2 = Workspace::empty();
    let mut recovery2 = Recovery::new();
    let restored = recovery2.recover(&mut ws2, record).expect("restores");
    assert!(restored.replay.is_ok(), "{:?}", restored.replay);
    assert_eq!(state_text(&ws2), before);
    assert!(ws2.cx.doc.is_modified(), "recovered work is unsaved work");
    assert!(!ws2.cx.doc.can_undo(), "the history starts here");
    assert!(!ws2.cx.doc.can_redo());
    assert_eq!(ws2.location.as_deref(), record.location.as_deref());
    assert_eq!(ws2.cx.doc.state.name, "bracket");
    assert_eq!(ws2.cx.doc.meta.id, ws.cx.doc.meta.id);
    assert_eq!(
        ws2.cx.build.shapes[0].mesh.volume(),
        ws.cx.build.shapes[0].mesh.volume()
    );
    // Taking over the record: the next sync rewrites it in place.
    let key = record.key.clone();
    sync(&mut recovery2, &ws2, &mut store);
    assert_eq!(store.list(), [key]);
}

#[test]
fn a_part_never_saved_is_recorded_as_a_new_part() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let before = state_text(&ws);
    let mut store = MemoryRecoveryStore::default();
    sync(&mut Recovery::new(), &ws, &mut store);
    let record = records(&store).remove(0);
    assert_eq!(record.snapshot, None);
    assert_eq!(record.location, None);
    assert_eq!(record.name, "Part1");

    let mut ws2 = Workspace::empty();
    Recovery::new().recover(&mut ws2, &record).unwrap();
    assert_eq!(state_text(&ws2), before);
    assert_eq!(ws2.location, None);
    assert_eq!(ws2.cx.doc.meta.id, ws.cx.doc.meta.id);
}

#[test]
fn save_makes_a_fresh_snapshot_and_no_save_means_no_record() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    sync(&mut recovery, &ws, &mut store);
    assert_eq!(records(&store)[0].snapshot, None);

    // Saved: nothing is unsaved, nothing is kept.
    ws.saved("C:\\parts\\a.kpart".into());
    let saved_text = ws.document_text();
    sync(&mut recovery, &ws, &mut store);
    assert!(store.list().is_empty());

    // Changed again: the snapshot is the saved document, the steps are the
    // ones since.
    pad(&mut ws, 20.0, 3.0);
    sync(&mut recovery, &ws, &mut store);
    let record = records(&store).remove(0);
    assert_eq!(record.snapshot.as_deref(), Some(saved_text.as_str()));
    assert_eq!(record.location.as_deref(), Some("C:\\parts\\a.kpart"));
    let all = ws.journal().steps.len();
    assert!(record.steps.len() < all, "{} of {all}", record.steps.len());
    let mut ws2 = Workspace::empty();
    Recovery::new().recover(&mut ws2, &record).unwrap();
    assert_eq!(state_text(&ws2), state_text(&ws));

    // Saved with no further changes: removed again.
    ws.saved("C:\\parts\\a.kpart".into());
    sync(&mut recovery, &ws, &mut store);
    assert!(store.list().is_empty());
}

#[test]
fn steps_appended_one_by_one_equal_a_record_written_at_once() {
    let mut ws = Workspace::new();
    let mut one_by_one = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    // The same actions as `pad`, with a write after each.
    assert!(ws.run("sketch"));
    sync(&mut recovery, &ws, &mut one_by_one);
    let xy = ws.cx.doc.state.features[0].id;
    ws.click(xy, false);
    sync(&mut recovery, &ws, &mut one_by_one);
    assert!(ws.run("rectangle"));
    ws.point(v(0.0, 0.0), 0.0);
    sync(&mut recovery, &ws, &mut one_by_one);
    ws.point(v(30.0, 10.0), 0.0);
    assert!(ws.run("exit_sketch"));
    sync(&mut recovery, &ws, &mut one_by_one);
    assert!(ws.run("pad"));
    ws.set_field("f_length", FieldValue::Length(5.0));
    sync(&mut recovery, &ws, &mut one_by_one);
    ws.ok();
    sync(&mut recovery, &ws, &mut one_by_one);

    let mut at_once = MemoryRecoveryStore::default();
    sync(&mut Recovery::new(), &ws, &mut at_once);
    let (a, b) = (records(&one_by_one), records(&at_once));
    assert_eq!(a.len(), 1);
    assert_eq!(a, b);
    assert!(a[0].steps.len() >= 8);
}

#[test]
fn a_drag_in_flight_is_written_when_it_ends_and_rewrites_nothing_before() {
    let mut ws = Workspace::new();
    assert!(ws.run("sketch"));
    let xy = ws.cx.doc.state.features[0].id;
    ws.click(xy, false);
    assert!(ws.run("rectangle"));
    ws.point(v(0.0, 0.0), 0.0);
    ws.point(v(30.0, 10.0), 0.0);
    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    assert!(ws.drag_start());
    sync(&mut recovery, &ws, &mut store);
    let before = records(&store)[0].steps.len();
    // A step that later moves are folded into is not written until something
    // follows it.
    ws.drag(&[]);
    sync(&mut recovery, &ws, &mut store);
    ws.drag(&[]);
    sync(&mut recovery, &ws, &mut store);
    assert_eq!(records(&store)[0].steps.len(), before);
    ws.drag_end();
    sync(&mut recovery, &ws, &mut store);
    let record = records(&store).remove(0);
    assert_eq!(record.steps.len(), before + 2);
    assert!(matches!(record.steps[before], Step::Drag { .. }));
    assert!(matches!(record.steps[before + 1], Step::DragEnd));
}

#[test]
fn a_failing_step_keeps_the_earlier_ones_and_says_which() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut store = MemoryRecoveryStore::default();
    sync(&mut Recovery::new(), &ws, &mut store);
    let mut record = records(&store).remove(0);
    let good = record.steps.len();
    record.steps.insert(
        good - 3,
        Step::Click {
            feature: crate::doc::FeatureId(9999),
            additive: false,
            at: None,
        },
    );
    let mut ws2 = Workspace::empty();
    let restored = Recovery::new().recover(&mut ws2, &record).unwrap();
    let failure = restored.replay.failure.as_ref().expect("refused");
    assert_eq!(failure.step, good - 2);
    assert_eq!(restored.replay.done, good - 3);
    // What was rebuilt up to there is there: the sketch exists, the pad not.
    assert!(ws2.cx.doc.is_modified());
    assert!(ws2.cx.doc.state.features.len() > 4);
    assert!(restored
        .stopped_text("Part1", ws2.lang)
        .unwrap()
        .contains("step"));
}

#[test]
fn several_documents_give_several_records_and_closing_removes_them() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    ws.new_document();
    pad(&mut ws, 20.0, 6.0);
    ws.new_document(); // untouched: no record
    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    sync(&mut recovery, &ws, &mut store);
    let all = records(&store);
    assert_eq!(all.len(), 2);
    let names: Vec<&str> = all.iter().map(|r| r.name.as_str()).collect();
    assert!(
        names.contains(&"Part1") && names.contains(&"Part2"),
        "{names:?}"
    );
    assert_ne!(all[0].key, all[1].key);
    // Closing a document drops its record.
    assert!(ws.close_document(1, true).is_ok());
    sync(&mut recovery, &ws, &mut store);
    assert_eq!(records(&store).len(), 1);
    // A normal exit drops what is left.
    recovery.clear(&mut store);
    assert!(store.list().is_empty());
}

#[test]
fn with_the_option_off_nothing_is_written_and_what_was_is_removed() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    let report = recovery.sync(&ws, &mut store, false);
    assert!(report.problems.is_empty());
    assert!(store.list().is_empty());
    sync(&mut recovery, &ws, &mut store);
    assert_eq!(store.list().len(), 1);
    recovery.sync(&ws, &mut store, false);
    assert!(store.list().is_empty());
}

#[test]
fn a_record_waiting_for_the_user_is_not_overwritten_by_the_same_document() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut store = MemoryRecoveryStore::default();
    sync(&mut Recovery::new(), &ws, &mut store);
    let waiting = store.list();
    let waiting_text = store.read(&waiting[0]).unwrap();

    // The next run opens the same document by hand and changes it before
    // the user decided about the record.
    let mut ws2 = Workspace::empty();
    ws2.opened(&ws.document_text(), Some("C:\\p\\b.kpart".into()));
    pad(&mut ws2, 10.0, 2.0);
    let mut recovery2 = Recovery::new();
    sync(&mut recovery2, &ws2, &mut store);
    assert_eq!(store.list().len(), 2);
    assert_eq!(store.read(&waiting[0]).unwrap(), waiting_text);
}

#[test]
fn a_cut_last_line_is_ignored_not_fatal() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut store = MemoryRecoveryStore::default();
    sync(&mut Recovery::new(), &ws, &mut store);
    let key = store.list().remove(0);
    let text = store.read(&key).unwrap();
    let full = Record::parse(&text).unwrap();
    assert!(!full.damaged);
    let cut = &text[..text.len() - 12];
    let part = Record::parse(cut).unwrap();
    assert!(part.damaged);
    assert_eq!(part.steps.len(), full.steps.len() - 1);
    assert_eq!(part.steps[..], full.steps[..part.steps.len()]);
    // Not a record, or one of a newer program: an error, nothing else.
    assert!(Record::parse("").is_err());
    assert!(Record::parse("{\"a\":1}").is_err());
    assert!(Record::parse("{\"openkangal_recovery\":9}\n").is_err());
    // Version 0 was never written.
    let v0 = "{\"openkangal_recovery\":0,\"document\":\"d1\",\"name\":\"Part3\",\"location\":null,\"snapshot\":null}\n";
    assert!(Record::parse(v0).is_err());
    store.write("junk", "hello").unwrap();
    assert_eq!(
        records(&store).len(),
        1,
        "unreadable records are not listed"
    );
}

/// A store that refuses.
struct Refusing(StoreError);

impl RecoveryStore for Refusing {
    fn list(&self) -> Vec<String> {
        Vec::new()
    }
    fn read(&self, _: &str) -> Option<String> {
        None
    }
    fn write(&mut self, _: &str, _: &str) -> Result<(), StoreError> {
        Err(self.0.clone())
    }
    fn append(&mut self, _: &str, _: &str) -> Result<(), StoreError> {
        Err(self.0.clone())
    }
    fn remove(&mut self, _: &str) {}
}

#[test]
fn a_store_that_refuses_is_reported_and_does_not_break_the_session() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut recovery = Recovery::new();
    let mut large = Refusing(StoreError::TooLarge);
    let report = recovery.sync(&ws, &mut large, true);
    assert_eq!(
        report.problems,
        [Problem::TooLarge {
            name: "Part1".into()
        }]
    );
    // Said once: the same document is not tried again until its snapshot
    // changes.
    assert!(recovery.sync(&ws, &mut large, true).problems.is_empty());
    let mut broken = Refusing(StoreError::Failed("disk full".into()));
    let mut recovery = Recovery::new();
    assert_eq!(recovery.sync(&ws, &mut broken, true).problems.len(), 1);
    pad(&mut ws, 20.0, 2.0);
    assert!(recovery.sync(&ws, &mut broken, true).problems.is_empty());
}

/// A store in memory that, like the desktop's folder, several program runs
/// share (`tracks_runs`) without a lock to ask: heartbeats decide.
#[derive(Clone, Default)]
struct SharedFolder(MemoryRecoveryStore);

impl RecoveryStore for SharedFolder {
    fn list(&self) -> Vec<String> {
        self.0.list()
    }
    fn read(&self, key: &str) -> Option<String> {
        self.0.read(key)
    }
    fn write(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
        self.0.write(key, text)
    }
    fn append(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
        self.0.append(key, text)
    }
    fn remove(&mut self, key: &str) {
        self.0.remove(key)
    }
    fn tracks_runs(&self) -> bool {
        true
    }
}

#[test]
fn a_second_run_does_not_offer_the_records_of_a_run_that_is_still_alive() {
    use crate::recovery::{Keeper, RUN_TIMEOUT};
    let folder = SharedFolder::default();
    // The first run works on a bracket and keeps its record.
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    pad(&mut ws, 12.0, 8.0);
    let mut first = Keeper::new(Box::new(folder.clone()));
    assert!(first.sync(&ws).problems.is_empty());
    first.beat_at(Some(1_000));
    let record_keys: Vec<String> = records(&folder).into_iter().map(|r| r.key).collect();
    assert_eq!(record_keys.len(), 1);

    // A second run starts while the first is alive: nothing to recover,
    // and it neither discards nor takes the record.
    let mut second = Keeper::new(Box::new(folder.clone()));
    assert!(second.pending_at(Some(1_010)).is_empty());
    assert!(second.has_others(Some(1_010)));
    assert!(!second.discard(&record_keys[0]));
    let mut ws2 = Workspace::empty();
    assert!(second.recover(&mut ws2, &record_keys[0]).is_err());
    assert_eq!(records(&folder).len(), 1, "the record stays");

    // The first run beats on: still alive long after it started.
    first.beat_at(Some(1_000 + RUN_TIMEOUT));
    assert!(second.pending_at(Some(1_000 + RUN_TIMEOUT + 10)).is_empty());

    // It ends without a word (a crash): once its heartbeat is old, its
    // record is offered as before and its mark is gone.
    drop(first);
    let late = Some(1_000 + 2 * RUN_TIMEOUT + 1);
    assert!(!second.has_others(late));
    let offered = second.pending_at(late);
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].key, record_keys[0]);
    let marks = folder.list().into_iter().filter(|k| k.starts_with("run-"));
    assert_eq!(marks.count(), 1, "only the second run's own mark is left");
    let restored = second.recover(&mut ws2, &record_keys[0]).unwrap();
    assert!(restored.replay.failure.is_none());
    assert_eq!(state_text(&ws2), state_text(&ws));

    // A run that ends normally removes its records and its mark.
    second.exit();
    assert!(folder.list().is_empty(), "{:?}", folder.list());
}

#[test]
fn a_store_that_does_not_track_runs_offers_every_record_as_before() {
    use crate::recovery::Keeper;
    let store = MemoryRecoveryStore::default();
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let mut first = Keeper::new(Box::new(store.clone()));
    first.sync(&ws);
    // A browser tab opened beside it: the record is offered (the web keeps
    // its behaviour), and no mark is written.
    let mut second = Keeper::new(Box::new(store.clone()));
    assert_eq!(second.pending_at(Some(1)).len(), 1);
    assert!(store.list().iter().all(|k| !k.starts_with("run-")));
}

/// The product never saved: its record is the whole product (Insert
/// Existing Component happens in the workspace, not in the journal), and a
/// crash gives it back as a product with its components, not as an empty
/// part with product steps replayed on it.
#[test]
fn an_unsaved_product_is_recovered_as_that_product() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let plate = ws.document_text();
    let product = ws.new_product();
    ws.click(crate::product::root_item(), false);
    assert!(ws.run("asm_existing_component"));
    assert_eq!(
        ws.take_file_request(),
        Some(crate::command::FileRequest::OpenComponents)
    );
    let made = ws.component_files(vec![
        (plate.clone(), Some("/work/Plate.kpart".into())),
        (plate, Some("/work/Plate.kpart".into())),
    ]);
    assert_eq!(made, 2);
    assert!(ws.activate_document(product));
    assert!(ws.cx.doc.is_modified());
    let before = serde_json::to_string(ws.cx.doc.state.product.as_ref().unwrap()).unwrap();
    let names: Vec<String> = ws
        .components(product)
        .into_iter()
        .map(|c| c.instance)
        .collect();
    assert_eq!(names.len(), 2);

    let mut store = MemoryRecoveryStore::default();
    sync(&mut Recovery::new(), &ws, &mut store);
    let record = records(&store)
        .into_iter()
        .find(|r| r.kind == DocKind::Product)
        .expect("a product record");
    assert!(record.steps.is_empty(), "the whole product, no steps");
    assert_eq!(record.location, None);
    assert!(record.text().contains("\"kind\":\"product\""));

    // Another run: the product comes back, unsaved, with both instances.
    let mut ws2 = Workspace::empty();
    let restored = Recovery::new().recover(&mut ws2, &record).unwrap();
    assert!(restored.replay.is_ok(), "{:?}", restored.replay);
    assert!(ws2.is_product(), "a product, not a part");
    assert!(ws2.cx.doc.is_modified());
    assert_eq!(ws2.location, None);
    assert_eq!(ws2.cx.doc.meta.id, ws.cx.doc.meta.id);
    assert_eq!(
        serde_json::to_string(ws2.cx.doc.state.product.as_ref().unwrap()).unwrap(),
        before
    );
    let again: Vec<String> = ws2
        .components(restored.document)
        .into_iter()
        .map(|c| c.instance)
        .collect();
    assert_eq!(again, names);
}

/// The drawing never saved: a sheet added and renamed is in its record and
/// comes back as a drawing with the paper chosen when it was made.
#[test]
fn an_unsaved_drawing_is_recovered_as_that_drawing() {
    let mut ws = Workspace::new();
    ws.new_drawing();
    assert_eq!(ws.active_id(), Some("drw_new_drawing"));
    ws.set_field(
        "f_drw_paper",
        FieldValue::Choice {
            options: crate::drawing::Paper::KEYS,
            selected: 3,
        },
    );
    ws.ok();
    assert!(ws.run("drw_new_sheet"));
    assert!(ws.run("drw_rename_sheet"));
    ws.set_field_text("f_drw_name", "Sections");
    ws.ok();
    assert!(ws.cx.doc.is_modified());
    let before = serde_json::to_string(ws.cx.doc.drawing().unwrap()).unwrap();

    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    sync(&mut recovery, &ws, &mut store);
    let all = records(&store);
    assert_eq!(all.len(), 1, "the untouched part has none");
    let record = &all[0];
    assert_eq!(record.kind, DocKind::Drawing);
    assert_eq!(record.name, "Drawing1");
    // Nothing changed: nothing written again.
    store.remove(&record.key);
    sync(&mut recovery, &ws, &mut store);
    assert!(
        store.list().is_empty(),
        "the same state is not written twice"
    );

    let mut ws2 = Workspace::empty();
    let restored = Recovery::new().recover(&mut ws2, record).unwrap();
    assert!(restored.replay.is_ok(), "{:?}", restored.replay);
    assert!(ws2.cx.doc.is_drawing(), "a drawing, not a part");
    assert!(ws2.cx.doc.is_modified());
    assert_eq!(ws2.cx.doc.state.name, "Drawing1");
    assert_eq!(
        serde_json::to_string(ws2.cx.doc.drawing().unwrap()).unwrap(),
        before
    );
    let d = ws2.cx.doc.drawing().unwrap();
    assert_eq!(d.sheets.len(), 2);
    assert_eq!(d.sheets[1].name, "Sections");
    assert_eq!(d.sheets[0].paper, crate::drawing::Paper::A3);
}

/// A new document of a record without a snapshot is made of the record's
/// kind.
#[test]
fn new_documents_take_the_kind_of_their_record() {
    let text = "{\"openkangal_recovery\":1,\"kind\":\"part\",\"document\":\"d1\",\"name\":\"Part3\",\"location\":null,\"snapshot\":null}\n";
    let record = Record::parse(text).unwrap();
    assert_eq!(record.kind, DocKind::Part);
    let mut ws = Workspace::empty();
    Recovery::new().recover(&mut ws, &record).unwrap();
    assert!(!ws.is_product() && !ws.cx.doc.is_drawing());
    assert_eq!(ws.cx.doc.state.name, "Part3");
    for (kind, product, drawing) in [
        (DocKind::Product, true, false),
        (DocKind::Drawing, false, true),
    ] {
        let record = Record {
            kind,
            name: "New".into(),
            ..record.clone()
        };
        let read = Record::parse(&record.text()).unwrap();
        assert_eq!(read.kind, kind);
        let mut ws = Workspace::empty();
        Recovery::new().recover(&mut ws, &read).unwrap();
        assert_eq!(ws.is_product(), product);
        assert_eq!(ws.cx.doc.is_drawing(), drawing);
        assert_eq!(ws.cx.doc.state.name, "New");
    }
}

/// A long session: past `STEP_LIMIT` steps a part at rest is written whole
/// again, and the steps after go on being appended to that.
#[test]
fn a_long_session_writes_the_part_whole_again_past_the_step_limit() {
    use crate::recovery::STEP_LIMIT;
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    let body = ws.cx.doc.state.features.last().unwrap().id;
    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    sync(&mut recovery, &ws, &mut store);
    let mut guard = 0;
    while ws.recovery_step_count() <= STEP_LIMIT + 2 {
        ws.click(body, false);
        ws.click_empty();
        guard += 1;
        assert!(guard < 2 * STEP_LIMIT, "clicks are steps");
    }
    sync(&mut recovery, &ws, &mut store);
    let record = records(&store).remove(0);
    assert!(
        record.steps.is_empty(),
        "written whole: {}",
        record.steps.len()
    );
    assert!(record.snapshot.is_some());
    // Changed again: appended to the whole record.
    pad(&mut ws, 12.0, 3.0);
    let before = state_text(&ws);
    sync(&mut recovery, &ws, &mut store);
    let record = records(&store).remove(0);
    assert!(!record.steps.is_empty());
    assert!(record.steps.len() < STEP_LIMIT);
    let mut ws2 = Workspace::empty();
    let restored = Recovery::new().recover(&mut ws2, &record).unwrap();
    assert!(restored.replay.is_ok(), "{:?}", restored.replay);
    assert_eq!(state_text(&ws2), before);
}

/// Undo of a change made before the last save: the record has no history to
/// undo in, so it holds the part as it is now.
#[test]
fn an_undo_past_the_last_save_is_recovered() {
    let mut ws = Workspace::new();
    pad(&mut ws, 30.0, 5.0);
    ws.saved("/work/Part1.kpart".into());
    let mut store = MemoryRecoveryStore::default();
    let mut recovery = Recovery::new();
    sync(&mut recovery, &ws, &mut store);
    assert!(records(&store).is_empty());
    assert!(ws.run("undo"));
    let undone = state_text(&ws);
    sync(&mut recovery, &ws, &mut store);
    let record = records(&store).remove(0);
    assert!(record.steps.is_empty(), "written whole");
    pad(&mut ws, 8.0, 2.0);
    let now = state_text(&ws);
    assert_ne!(now, undone);
    sync(&mut recovery, &ws, &mut store);
    let record = records(&store).remove(0);
    let mut ws2 = Workspace::empty();
    let restored = Recovery::new().recover(&mut ws2, &record).unwrap();
    assert!(restored.replay.is_ok(), "{:?}", restored.replay);
    assert_eq!(state_text(&ws2), now);
}

/// A drawing has no steps to count: its record says when it changed and that
/// it holds the whole of it. Saved, nothing of it is left.
#[test]
fn a_record_without_steps_tells_its_time_and_goes_with_a_save() {
    use crate::i18n::Lang;
    use crate::recovery::Keeper;
    let store = MemoryRecoveryStore::default();
    let mut ws = Workspace::empty();
    ws.new_drawing();
    ws.ok();
    assert!(ws.run("drw_new_sheet"));
    ws.cx.camera = Some(crate::view_settings::CameraState {
        target: glam::DVec3::ZERO,
        rot: glam::DQuat::IDENTITY,
        height: 100.0,
        perspective: false,
    });
    let mut keeper = Keeper::new(Box::new(store.clone()));
    keeper.sync(&ws);
    let all = records(&store);
    assert_eq!(all.len(), 1);
    // The time of the write, where there is a clock; tests have none.
    let clock = crate::platform::now_secs().is_some();
    assert_eq!(all[0].last_at.is_some(), clock);
    let mut timed = all[0].clone();
    timed.last_at = Some(1_000);
    let again = crate::recovery::Record::parse(&timed.text()).unwrap();
    assert_eq!(again.last_at, Some(1_000), "the record keeps its time");
    assert_eq!(all[0].unsaved_text(Lang::En), "Whole document");
    ws.saved("C:\\drawings\\frame.kdraw".into());
    for _ in 0..2 {
        keeper.sync(&ws);
        assert!(store.list().is_empty(), "{:?}", store.list());
    }
}

/// The view beside a record is no document, and goes when its record is gone.
#[test]
fn a_view_without_its_record_is_not_asked_about_and_goes() {
    use crate::recovery::Keeper;
    let mut store = MemoryRecoveryStore::default();
    let view = r#"{"name":"","target":[1.0,2.0,3.0],"rotation":[0.0,0.0,0.0,1.0],"height":9.0}"#;
    let record = "{\"openkangal_recovery\":1,\"kind\":\"part\",\"document\":\"a\",\"name\":\"A\",\"location\":null,\"snapshot\":null}\n";
    store.write("a", record).unwrap();
    store.write("view-a", view).unwrap();
    store.write("view-gone", view).unwrap();
    let mut keeper = Keeper::new(Box::new(store.clone()));
    assert_eq!(store.list(), ["a", "view-a"]);
    assert!(keeper.unreadable().is_empty());
    assert!(keeper.discard("a"));
    assert!(store.list().is_empty());
}

#[test]
fn records_that_cannot_be_opened_are_named_and_deleted_only_when_asked() {
    use crate::recovery::Keeper;
    let store = MemoryRecoveryStore::default();
    store.clone().write("cut", "{\"openkangal_rec").unwrap();
    let newer = "{\"openkangal_recovery\":99}\n";
    store.clone().write("later", newer).unwrap();
    let mut keeper = Keeper::new(Box::new(store.clone()));
    assert!(keeper.pending().is_empty());
    keeper.ask();
    assert!(keeper.question().is_some());
    let text = |k: &Keeper, i: usize| k.asked_unreadable()[i].reason(crate::i18n::Lang::En);
    assert!(text(&keeper, 0).contains("Damaged"));
    assert!(text(&keeper, 1).contains("newer"));
    assert_eq!(keeper.asked_unreadable()[0].name, None);
    assert!(keeper.discard_unreadable("cut"));
    assert!(!keeper.discard_unreadable("cut"));
    assert!(keeper.question().is_some());
    assert_eq!(store.list(), ["later"]);
    assert!(keeper.discard_unreadable("later"));
    assert!(keeper.question().is_none(), "nothing left to ask");
}
