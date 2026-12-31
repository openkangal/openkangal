// SPDX-License-Identifier: AGPL-3.0-or-later
//! The recovery question: what an answer does, and how its rows read.

use crate::i18n::Lang;
use crate::journal::Step;
use crate::recovery::{Keeper, MemoryRecoveryStore, RecoveryStore};
use crate::recovery_question::{age_text, Answer};
use crate::workspace::Workspace;

/// A store with the records of three new parts, as a crash leaves them.
fn crashed() -> MemoryRecoveryStore {
    let store = MemoryRecoveryStore::default();
    let mut ws = Workspace::new();
    for k in 0..3 {
        if k > 0 {
            ws.new_document();
        }
        assert!(ws.run("sketch"));
        let plane = ws.cx.doc.state.features[0].id;
        ws.click(plane, false);
        assert!(ws.run("exit_sketch"));
    }
    Keeper::new(Box::new(store.clone())).sync(&ws);
    assert_eq!(store.list().len(), 3);
    store
}

fn asked(store: &MemoryRecoveryStore) -> (Keeper, Vec<String>) {
    let mut keeper = Keeper::new(Box::new(store.clone()));
    keeper.ask();
    let keys = keeper.question().expect("the question is open");
    let keys = keys.iter().map(|a| a.record.key.clone()).collect();
    (keeper, keys)
}

#[test]
fn later_closes_the_question_and_keeps_every_record() {
    let store = crashed();
    let (mut keeper, _) = asked(&store);
    let mut ws = Workspace::new();
    let done = keeper.answer(&mut ws, Answer::Later, None).unwrap();
    assert!(done.recovered.is_empty() && done.discarded.is_empty());
    assert!(keeper.question().is_none());
    assert_eq!(store.list().len(), 3);
    // It is answered once.
    assert!(keeper.answer(&mut ws, Answer::Later, None).is_err());
}

/// What this program cannot open is told once; a word of it again only when
/// something is new.
#[test]
fn records_nobody_can_open_are_asked_about_once() {
    let newer = r#"{"openkangal_recovery":9999,"name":"Bracket"}"#;
    for text in [newer, "cut off in the mid"] {
        let mut store = MemoryRecoveryStore::default();
        store.write("a", text).unwrap();
        let mut ws = Workspace::new();
        let (mut keeper, keys) = asked(&store);
        assert!(keys.is_empty());
        assert_eq!(keeper.asked_unreadable().len(), 1, "{text}");
        keeper.answer(&mut ws, Answer::Later, None).unwrap();
        // The next start does not ask, and the record is there and listed.
        let mut next = Keeper::new(Box::new(store.clone()));
        next.ask();
        assert!(next.question().is_none(), "{text}");
        assert_eq!(next.unreadable().len(), 1, "only the record");
        assert!(store.read("a").is_some());
        // Another one is news, and so is the first written again.
        store.write("b", text).unwrap();
        let (mut keeper, _) = asked(&store);
        keeper.answer(&mut ws, Answer::Later, None).unwrap();
        store.write("a", &format!("{text} ")).unwrap();
        let (mut keeper, _) = asked(&store);
        // All deleted: nothing is left in the store.
        keeper.discard_all_unreadable();
        assert!(keeper.question().is_none());
        let mut next = Keeper::new(Box::new(store.clone()));
        next.ask();
        assert!(next.question().is_none());
        assert!(next.unreadable().is_empty());
    }
}

#[test]
fn an_answer_takes_the_checked_records_or_the_named_ones() {
    let store = crashed();
    let (mut keeper, keys) = asked(&store);
    let mut ws = Workspace::new();
    keeper.check(&keys[0], false);
    let done = keeper.answer(&mut ws, Answer::Recover, None).unwrap();
    assert_eq!(done.recovered.len(), 2, "{done:?}");
    assert!(done.problems.is_empty(), "{done:?}");
    assert_eq!(ws.documents().len(), 3);

    let store = crashed();
    let (mut keeper, keys) = asked(&store);
    let unknown = ["nope".to_owned()];
    assert!(keeper
        .answer(&mut ws, Answer::Discard, Some(&unknown))
        .is_err());
    assert!(keeper.question().is_some(), "a wrong key decides nothing");
    let done = keeper
        .answer(&mut ws, Answer::Discard, Some(&keys[1..2]))
        .unwrap();
    assert_eq!(done.discarded.len(), 1);
    assert_eq!(store.list().len(), 2);
    assert!(!store.list().contains(&keys[1]));
}

#[test]
fn records_decided_one_by_one_leave_the_question() {
    let store = crashed();
    let (mut keeper, keys) = asked(&store);
    let mut ws = Workspace::new();
    keeper.recover(&mut ws, &keys[0]).unwrap();
    assert!(keeper.discard(&keys[1]));
    assert_eq!(keeper.question().map(<[_]>::len), Some(1));
    assert!(keeper.discard(&keys[2]));
    assert!(keeper.question().is_none(), "nothing is left to ask");
}

#[test]
fn a_row_tells_what_was_done_and_how_long_ago() {
    let store = crashed();
    let (keeper, _) = asked(&store);
    let mut record = keeper.question().unwrap()[0].record.clone();
    let run = |command: &str| Step::Run {
        command: command.into(),
        sticky: false,
    };
    record.steps = vec![
        run("edge_fillet"),
        run("fit_all"),
        run("pad"),
        run("rectangle"),
        run("pad"),
    ];
    let text = record.contents_text(Lang::En);
    assert!(text.starts_with("Pad x2, "), "{text}");
    assert!(
        !text.contains("Rectangle") && !text.contains("Fit"),
        "{text}"
    );

    let age = |s: u64| age_text(1_000_000, 1_000_000 + s, Lang::En);
    assert_eq!(age(20), "just now");
    assert_eq!(age(5 * 60), "5 min ago");
    assert_eq!(age(3 * 3600 + 60), "3 h ago");
    assert_eq!(age(8 * 86_400), "8 days ago");
}

/// The view a document was looked at from comes back with it, and its text
/// goes with the record.
#[test]
fn a_recovered_part_is_looked_at_from_where_it_was() {
    use crate::command::ViewRequest;
    use crate::view_settings::CameraState;
    let store = MemoryRecoveryStore::default();
    let mut ws = Workspace::new();
    assert!(ws.run("sketch"));
    let plane = ws.cx.doc.state.features[0].id;
    ws.click(plane, false);
    assert!(ws.run("exit_sketch"));
    let camera = CameraState {
        target: glam::DVec3::new(3.0, 4.0, 5.0),
        rot: glam::DQuat::from_rotation_x(0.5),
        height: 120.0,
        perspective: false,
    };
    ws.cx.camera = Some(camera);
    Keeper::new(Box::new(store.clone())).sync(&ws);
    assert_eq!(store.list().len(), 2, "{:?}", store.list());

    let (mut keeper, keys) = asked(&store);
    assert_eq!(keys.len(), 1);
    let mut ws = Workspace::new();
    keeper.recover(&mut ws, &keys[0]).unwrap();
    let Some(ViewRequest::Camera(back)) = ws.cx.view_requests.last().copied() else {
        panic!("{:?}", ws.cx.view_requests);
    };
    assert!(back.target.abs_diff_eq(camera.target, 1e-9));
    assert!(back.rot.abs_diff_eq(camera.rot, 1e-9));
    keeper.exit();
    assert!(store.list().is_empty(), "{:?}", store.list());
}
