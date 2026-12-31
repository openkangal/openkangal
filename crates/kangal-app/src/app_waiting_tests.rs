// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window while one waits (docs/design/long-operations.md, "While one
//! waits"), with work that is held on purpose.

use super::long_ops::{Kind, Mode, WAIT};
use super::long_ops_tests::{key, typed};
use super::tests::{harness, rectangle_sketch};
use super::App;
use eframe::egui;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::Harness;
use kangal_core::progress;
use kangal_core::shortcuts::Shortcut;
use kangal_core::workspace::Workspace;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type H = Harness<'static, App>;

/// A window that gives its work away and never waits for it in the frame.
fn window(quiet: f64) -> H {
    let mut h = harness();
    h.run_steps(3);
    let jobs = &mut h.state_mut().jobs;
    jobs.mode = Mode::Worker {
        wait: Duration::ZERO,
    };
    jobs.quiet = quiet;
    h
}

/// Work that tells a step and goes on until `go` or a stop; `stopped` says
/// that it was stopped.
fn hold(h: &mut H, kind: Kind, go: &Arc<AtomicBool>) -> Arc<AtomicBool> {
    let (go, stopped) = (go.clone(), Arc::new(AtomicBool::new(false)));
    let told = stopped.clone();
    h.state_mut().event(kind, "pad", move |_| {
        let p = progress::current().expect("a progress");
        p.step("progress_clash", "A - B", 1, 9);
        while !go.load(Ordering::SeqCst) {
            if p.cancelled() {
                told.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    h.step();
    assert!(h.state().jobs.away(), "it is with the worker");
    stopped
}

/// Frames until `done`.
fn until(h: &mut H, what: &str, done: impl Fn(&H) -> bool) {
    let start = Instant::now();
    while !done(h) {
        typed(h, vec![]);
        std::thread::sleep(Duration::from_millis(1));
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
    }
}

#[test]
fn the_panel_tells_the_step_moves_and_passes_stop_on() {
    let mut h = window(0.0);
    let stopped = hold(&mut h, Kind::Command, &Arc::default());
    until(&mut h, "the step", |h| {
        h.query_by_label("Checking A - B (2 of 9)").is_some() && h.query_by_label("Stop").is_some()
    });
    assert!(h.query_by_label_contains("so far").is_some());
    // Nothing happens but the time, and the picture is another one.
    let picture = |h: &H| format!("{:?}", h.output().shapes);
    let before = picture(&h);
    h.run_steps(5);
    assert!(h.state().jobs.away());
    assert_ne!(picture(&h), before, "it stands still");
    h.get_by_label("Stop").click();
    until(&mut h, "back", |h| !h.state().jobs.busy());
    assert!(stopped.load(Ordering::SeqCst));
    h.run_steps(2);
    assert!(h.query_by_label("Stop").is_none());
    assert!(h.state().session.has_document());
}

#[test]
fn short_work_shows_nothing() {
    let mut h = window(60.0);
    let go = Arc::new(AtomicBool::new(false));
    hold(&mut h, Kind::Command, &go);
    for _ in 0..10 {
        h.step();
        assert!(h.query_by_label_contains("so far").is_none());
    }
    go.store(true, Ordering::SeqCst);
    until(&mut h, "back", |h| !h.state().jobs.busy());
}

#[test]
fn work_that_ends_by_a_panic_is_told_and_the_documents_stay() {
    let mut h = window(0.0);
    let open = h.state().session.documents().len();
    h.state_mut().event(Kind::Command, "pad", |_| {
        panic!("on purpose (test)");
    });
    h.step();
    until(&mut h, "back", |h| !h.state().jobs.busy());
    let told = h.state().session.notice_text().expect("a notice");
    assert!(told.contains("Your documents are open"), "{told}");
    assert_eq!(h.state().session.documents().len(), open);
}

#[test]
fn what_one_frame_asks_for_is_done_in_its_order() {
    let mut h = window(0.0);
    let done: Arc<Mutex<Vec<usize>>> = Arc::default();
    for k in 0..5 {
        let done = done.clone();
        let kind = [Kind::Value, Kind::Command][k % 2];
        let op = move |_: &mut Workspace| done.lock().unwrap().push(k);
        h.state_mut().event(kind, "", op);
    }
    h.step();
    until(&mut h, "back", |h| !h.state().jobs.busy());
    assert_eq!(*done.lock().unwrap(), [0, 1, 2, 3, 4]);
}

/// Before the panel stands nobody can know that the window is not ready: what
/// is pressed waits. Under the panel it goes nowhere.
#[test]
fn what_is_pressed_waits_until_the_panel_stands() {
    let mut h = window(60.0);
    let go = Arc::new(AtomicBool::new(false));
    hold(&mut h, Kind::Command, &go);
    typed(&mut h, vec![egui::Event::Text("7".into())]);
    assert!(h.state().held_input.waits());
    go.store(true, Ordering::SeqCst);
    until(&mut h, "back, and typed", |h| {
        !h.state().jobs.busy() && !h.state().held_input.waits()
    });

    let mut h = window(0.0);
    let go = Arc::new(AtomicBool::new(false));
    hold(&mut h, Kind::Command, &go);
    h.step();
    assert!(h.query_by_label_contains("so far").is_some());
    typed(&mut h, vec![egui::Event::Text("7".into())]);
    assert!(!h.state().held_input.waits());
    go.store(true, Ordering::SeqCst);
    until(&mut h, "back", |h| !h.state().jobs.busy());
}

/// L, 1, 2 in one go, and the command of L takes its time.
#[test]
fn digits_after_a_shortcut_reach_the_tool_it_starts() {
    let mut h = window(60.0);
    h.state_mut().jobs.mode = Mode::Inline;
    h.state_mut().session.run("sketch");
    let xy = h.state().session.cx.doc.state.features[0].id;
    h.state_mut().session.click(xy, false);
    h.run_steps(60);
    let l = Shortcut::parse("L").unwrap();
    (h.state_mut().session).set_shortcut("line", l, false, false);
    h.state_mut().jobs.mode = Mode::Worker {
        wait: Duration::ZERO,
    };
    h.state_mut().event(Kind::Command, "", |_| {
        std::thread::sleep(Duration::from_millis(100));
    });
    typed(
        &mut h,
        vec![key(egui::Key::L), egui::Event::Text("l".into())],
    );
    assert!(h.state().jobs.away());
    for digit in ["1", "2"] {
        typed(&mut h, vec![egui::Event::Text(digit.into())]);
    }
    assert!(h.state().jobs.away(), "typed too late for this test");
    until(&mut h, "the value 12", |h| {
        h.query_all_by_role(egui::Role::TextInput)
            .any(|n| n.accesskit_node().value().as_deref() == Some("12"))
    });
    assert_eq!(h.state().session.active_id(), Some("line"));
}

#[test]
fn a_second_enter_on_a_slow_ok_goes_nowhere() {
    let mut h = harness();
    rectangle_sketch(&mut h);
    // Pad is a command of the part, not of the sketch.
    assert!(h.state_mut().session.run("exit_sketch"));
    h.run_steps(60);
    assert!(h.state_mut().session.run("pad"));
    h.run_steps(5);
    assert!(h.state().session.dialog().is_some());
    let jobs = &mut h.state_mut().jobs;
    jobs.mode = Mode::Worker {
        wait: Duration::ZERO,
    };
    jobs.quiet = 60.0;
    until(&mut h, "its preview", |h| {
        !h.state().jobs.busy() && !h.state().session.preview_due()
    });
    h.state_mut().jobs.pace = Some(Duration::from_millis(200));
    // One Enter in the frame of the first, one while the OK runs.
    typed(&mut h, vec![key(egui::Key::Enter), key(egui::Key::Enter)]);
    assert!(h.state().jobs.away(), "the OK is under way");
    typed(&mut h, vec![key(egui::Key::Enter)]);
    assert!(h.state().jobs.away(), "typed too late for this test");
    assert!(!h.state().held_input.waits());
    // What is typed for the next thing waits for it.
    typed(&mut h, vec![egui::Event::Text("7".into())]);
    assert!(h.state().held_input.waits());
    until(&mut h, "back", |h| {
        !h.state().jobs.busy() && !h.state().held_input.waits()
    });
    assert!(h.state().session.active_id().is_none());
}

/// Pressed under the panel in the very frame the workspace comes back, before
/// the window knew of it: lost as well.
#[test]
fn a_press_in_the_frame_of_the_return_is_lost() {
    let mut h = window(0.0);
    assert!(h.state_mut().session.run("pad"));
    let running = h.state().session.active_id();
    assert!(running.is_some());
    let go = Arc::new(AtomicBool::new(false));
    hold(&mut h, Kind::Command, &go);
    h.step();
    assert!(h.query_by_label_contains("so far").is_some());
    go.store(true, Ordering::SeqCst);
    // It is done long before the next frame, which brings Esc with it.
    std::thread::sleep(Duration::from_millis(200));
    typed(&mut h, vec![key(egui::Key::Escape)]);
    until(&mut h, "back", |h| !h.state().jobs.busy());
    assert_eq!(h.state().session.active_id(), running);
}

/// What the way to the worker and back costs a short event. Run by hand:
/// `cargo test -p kangal-app what_a_short_event_costs -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn what_a_short_event_costs() {
    let mut h = window(60.0);
    h.state_mut().jobs.mode = Mode::Worker { wait: WAIT };
    let mut frames = |event: bool| {
        let start = Instant::now();
        for _ in 0..300 {
            if event {
                h.state_mut().event(Kind::Command, "", |_| {});
            }
            h.step();
            assert!(!h.state().jobs.busy(), "back in its frame");
        }
        start.elapsed() / 300
    };
    let (without, with) = (frames(false), frames(true));
    eprintln!("a frame: {without:?}, with an event through the door: {with:?}");
}
