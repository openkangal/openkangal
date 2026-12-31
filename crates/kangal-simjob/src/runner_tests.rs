// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the runner with jobs run in place (`runner.rs`). Those with a
//! worker process are in `tests/process.rs`.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::{stop_asked, CodecError, Decoder, Encoder, ErrorKind, HeatedRod, JobFailure};
use crate::{Phase, Watch};

fn rod(elements: u32) -> HeatedRod {
    HeatedRod {
        length: 200.0,
        conductivity: 50.0,
        heat: 0.4,
        elements,
    }
}

/// Runs until it is told to stop, asking the plain function a mesher asks.
struct Endless;

impl Job for Endless {
    const NAME: &'static str = "endless";
    type Output = ();
    fn encode(&self, _: &mut Encoder) -> Result<(), CodecError> {
        Ok(())
    }
    fn decode(_: &mut Decoder<'_>) -> Result<Endless, CodecError> {
        Ok(Endless)
    }
    fn run(self, watch: &Watch<'_>) -> Result<(), JobFailure> {
        watch.stage("Wait", 0, 1)?;
        while !stop_asked() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        Err(JobFailure::Stopped)
    }
    fn encode_output(_: &(), _: &mut Encoder) -> Result<(), CodecError> {
        Ok(())
    }
    fn decode_output(_: &mut Decoder<'_>) -> Result<(), CodecError> {
        Ok(())
    }
}

struct Panics;

impl Job for Panics {
    const NAME: &'static str = "panics";
    type Output = ();
    fn encode(&self, _: &mut Encoder) -> Result<(), CodecError> {
        Ok(())
    }
    fn decode(_: &mut Decoder<'_>) -> Result<Panics, CodecError> {
        Ok(Panics)
    }
    fn run(self, watch: &Watch<'_>) -> Result<(), JobFailure> {
        watch.log("before");
        watch.stage("Solve", 1, 3)?;
        panic!("index out of range");
    }
    fn encode_output(_: &(), _: &mut Encoder) -> Result<(), CodecError> {
        Ok(())
    }
    fn decode_output(_: &mut Decoder<'_>) -> Result<(), CodecError> {
        Ok(())
    }
}

#[test]
fn the_rod_has_the_temperature_of_the_closed_form() {
    let mut stages = Vec::new();
    let out = run_in_place(rod(40), &mut |s: &Snapshot| {
        if let Some(stage) = &s.stage {
            if stages.last() != Some(&stage.name) {
                stages.push(stage.name.clone());
            }
        }
        true
    })
    .unwrap();
    assert_eq!(out.nodes.len(), 41);
    for (i, t) in out.nodes.iter().enumerate() {
        let x = 5.0 * i as f64;
        // q x (L - x) / (2 k); 40 K in the middle.
        let exact = 0.4 * x * (200.0 - x) / 100.0;
        assert!((t - exact).abs() < 1e-10, "at {x}: {t}, not {exact}");
    }
    assert_eq!(stages, ["Eliminate", "Substitute"]);
}

#[test]
fn a_follower_that_answers_no_stops_the_job() {
    let mut calls = 0;
    let e = run_in_place(rod(1_000_000), &mut |s: &Snapshot| {
        calls += 1;
        s.fraction.is_none_or(|f| f < 0.1)
    })
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Cancelled);
    assert_eq!(e.stage.unwrap().name, "Eliminate");
    // The fraction is passed on in steps, not for each of 1000 reports.
    assert!(calls < 60, "{calls} calls");
}

#[test]
fn a_refusal_and_a_panic_are_told_apart_and_keep_the_last_stage() {
    let runner = Runner::new(Launch::InPlace);
    let e = runner.submit(rod(1)).wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(e.detail.contains("two elements"), "{e}");

    let e = runner.submit(Panics).wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Crashed);
    assert!(e.detail.contains("index out of range"), "{e}");
    assert_eq!(e.stage.unwrap().index, 1);
    assert_eq!(e.log, ["before"]);

    // The queue goes on.
    assert!(runner.submit(rod(4)).wait().is_ok());
}

#[test]
fn jobs_wait_for_each_other_and_a_waiting_one_is_cancelled_at_once() {
    let runner = Runner::new(Launch::InPlace);
    let first = runner.submit(Endless);
    let second = runner.submit(rod(10));
    let third = runner.submit(rod(10));
    while first.snapshot().stage.is_none() {
        std::thread::yield_now();
    }
    assert_eq!(second.snapshot().phase, Phase::Queued);
    second.cancel();
    assert!(second.is_finished());
    assert_eq!(
        second.take().unwrap().unwrap_err().kind,
        ErrorKind::Cancelled
    );
    assert_eq!(third.snapshot().phase, Phase::Queued);
    first.cancel();
    assert_eq!(first.wait().unwrap_err().kind, ErrorKind::Cancelled);
    assert!(third.wait().is_ok());
}

#[test]
fn dropping_a_handle_or_the_runner_cancels() {
    let runner = Runner::new(Launch::InPlace);
    drop(runner.submit(Endless));
    // Would wait for ever behind a job that was not cancelled.
    assert!(runner.submit(rod(10)).wait().is_ok());

    let running = runner.submit(Endless);
    let waiting = runner.submit(rod(10));
    drop(runner);
    assert_eq!(running.wait().unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(waiting.wait().unwrap_err().kind, ErrorKind::Cancelled);
}

#[test]
fn a_cancel_after_the_end_leaves_the_outcome() {
    let runner = Runner::new(Launch::InPlace);
    let handle = runner.submit(rod(10));
    while !handle.is_finished() {
        std::thread::yield_now();
    }
    handle.cancel();
    assert!(handle.wait().is_ok());
}

#[test]
fn the_waker_hears_every_change_and_may_panic() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let runner = Runner::with_waker(
        Launch::InPlace,
        Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    );
    assert!(runner.submit(rod(10)).wait().is_ok());
    // Begun, one log line, two stages, over; the last may still be on its way.
    assert!(calls.load(Ordering::SeqCst) >= 4);

    let runner = Runner::with_waker(Launch::InPlace, Arc::new(|| panic!("no window")));
    // Panics when the job begins: the outcome never comes from the job, but
    // the caller is not left waiting and the queue goes on.
    for _ in 0..2 {
        assert_eq!(
            runner.submit(rod(10)).wait().unwrap_err().kind,
            ErrorKind::Crashed
        );
    }
}
