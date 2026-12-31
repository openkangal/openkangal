// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the windows that follow each other after a lost graphics device
//! (app/next_window.rs), with openers that open none.

use super::next_window;
use super::window::{Kept, Window};
use super::App;
use crate::files::MemoryFiles;
use kangal_core::command::FieldValue;
use kangal_core::recovery::{records, Keeper, MemoryRecoveryStore, RecoveryStore as _};
use kangal_core::session::Session;
use kangal_core::workspace::Workspace;
use kangal_core::DVec2;
use std::time::Duration;

/// A block drawn with the commands: only what a person does is in a record.
fn block(s: &mut Session) {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(DVec2::new(0.0, 0.0), 0.0);
    s.point(DVec2::new(40.0, 20.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
}

/// An application with a block that was never saved.
fn at_work(store: &MemoryRecoveryStore) -> App {
    kangal_core::platform::use_system_clock();
    let mut app = App::with_files(Box::new(MemoryFiles::default()))
        .with_recovery(Some(Box::new(store.clone())));
    block(&mut app.session);
    app
}

/// A window with `app` whose graphics device goes.
fn loses_its_device(app: App, kept: Kept) {
    let health = crate::gpu::Health::default();
    let mut app = app;
    app.watch_gpu(health.clone());
    let window = Window::with_app(app, kept, Duration::from_secs(60));
    health.report_lost("device removed (test)");
    drop(window);
}

/// The next window fails, by an error or by a panic: tried once, and the
/// application is given back with its documents.
#[test]
fn a_next_window_that_does_not_open_is_not_tried_forever() {
    for panics in [false, true] {
        let store = MemoryRecoveryStore::default();
        let mut first = Some(at_work(&store));
        let mut tried = 0;
        let kept = Kept::default();
        let left = next_window::run(&kept, |kept, opened| match first.take() {
            Some(app) => {
                opened.set(true);
                loses_its_device(app, kept);
                Ok(())
            }
            None => {
                tried += 1;
                assert!(!panics, "a system that opens no second window (test)");
                Err("no graphics device (test)")
            }
        });
        let app = left.expect("no error").expect("the application");
        assert_eq!(tried, 1);
        assert_eq!(app.session.cx.build.shapes.len(), 1);
    }
}

/// A window that closes is the end, and an error of the first one is told.
#[test]
fn a_closed_window_ends_the_run() {
    let kept = Kept::default();
    let ended = next_window::run(&kept, |_, opened| {
        opened.set(true);
        Ok::<(), String>(())
    });
    assert!(ended.expect("no error").is_none());
    let ended = next_window::run(&kept, |_, _| Err("no graphics device (test)"));
    assert_eq!(ended.err(), Some("no graphics device (test)"));
}

/// The program started in its place is offered the unsaved work at once,
/// also where the option writes no records; what is saved is named to be
/// opened.
#[test]
fn unsaved_work_is_left_for_the_program_that_takes_over() {
    for recovery in [true, false] {
        let store = MemoryRecoveryStore::default();
        let mut app = at_work(&store);
        app.session.cx.options.recovery = recovery;
        app.session.new_document();
        block(&mut app.session);
        app.session.saved("C:\\parts\\bracket.kpart".into());
        let left = app.leave_for_next();
        drop(app);
        assert_eq!(left.files, ["C:\\parts\\bracket.kpart"]);
        assert!(left.lost.is_empty());
        let kept: Vec<_> = records(&store).into_iter().map(|r| r.name).collect();
        assert_eq!(kept.len(), 1, "{recovery}: {kept:?} of {:?}", store.list());
        let mut next = Keeper::new(Box::new(store.clone()));
        let waiting = next.pending();
        let there: Vec<_> = store
            .list()
            .iter()
            .map(|k| (k.clone(), store.read(k)))
            .collect();
        assert_eq!(waiting.len(), 1, "{recovery}: {there:?}");
        let mut ws = Workspace::new();
        let back = next.recover(&mut ws, &waiting[0].key).expect("recovered");
        assert_eq!(ws.cx.build.shapes.len(), 1, "{recovery}: {back:?}");
    }
}

/// Without a place for records the names are said.
#[test]
fn work_that_cannot_be_kept_is_named() {
    let mut app = App::with_files(Box::new(MemoryFiles::default()));
    block(&mut app.session);
    let name = app.session.cx.doc.state.name.clone();
    assert_eq!(app.leave_for_next().lost, [name]);
}
