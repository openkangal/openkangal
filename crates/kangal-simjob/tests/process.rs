// SPDX-License-Identifier: AGPL-3.0-or-later
//! Jobs in a real worker process: result, progress, Cancel, crash, lack of
//! memory, foreign output, and a program that is ended from outside. The
//! worker is `test-worker/main.rs`.
//! See `docs/design/simulation-jobs.md`.
#![cfg(not(target_arch = "wasm32"))]

#[path = "../test-worker/jobs.rs"]
mod jobs;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use jobs::{Act, Trouble, Unknown};
use kangal_simjob::{
    run_in_place, ErrorKind, Handle, HeatedRod, JobError, Launch, Phase, Program, Runner,
};

const WORKER: &str = env!("CARGO_BIN_EXE_kangal-simjob-test-worker");

/// A folder of one test, in which nothing of a job may be left.
struct Place(PathBuf);

impl Place {
    fn new() -> Place {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "simjob-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        );
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("jobs")).unwrap();
        Place(path)
    }

    /// Where the job folders are made.
    fn jobs(&self) -> PathBuf {
        self.0.join("jobs")
    }

    fn pulse(&self) -> PathBuf {
        self.0.join("pulse")
    }

    fn program(&self) -> Program {
        Program::at(WORKER).folder(self.jobs())
    }

    fn runner(&self) -> Runner {
        Runner::new(Launch::Process(self.program()))
    }

    fn trouble(&self, act: Act) -> Trouble {
        Trouble {
            act,
            pulse: Some(self.pulse().to_str().unwrap().to_owned()),
        }
    }

    fn assert_no_job_folder(&self) {
        let left: Vec<_> = std::fs::read_dir(self.jobs())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert!(left.is_empty(), "left behind: {left:?}");
    }

    /// The process that let the pulse file grow has ended.
    fn assert_no_pulse(&self) {
        let size = || std::fs::metadata(self.pulse()).unwrap().len();
        let before = size();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(size(), before, "the worker still runs");
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < limit, "waited in vain until {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn rod(elements: u32) -> HeatedRod {
    HeatedRod {
        length: 200.0,
        conductivity: 50.0,
        heat: 0.4,
        elements,
    }
}

fn fails(place: &Place, act: Act) -> JobError {
    let e = place
        .runner()
        .submit(place.trouble(act))
        .wait()
        .unwrap_err();
    let stage = e.stage.as_ref().expect("the last stage");
    assert_eq!(
        (stage.name.as_str(), stage.index, stage.count),
        ("Solve", 1, 2)
    );
    assert_eq!(e.log[0], "20 000 nodes");
    place.assert_no_job_folder();
    e
}

fn wait_for_pulse<T>(place: &Place, handle: &Handle<T>) {
    until("the job works", || {
        assert!(!handle.is_finished(), "ended early");
        std::fs::metadata(place.pulse()).is_ok_and(|m| m.len() > 2)
    });
}

#[test]
fn a_worker_gives_the_closed_form_and_its_progress() {
    let place = Place::new();
    let mut stages = Vec::new();
    let out = place
        .runner()
        .run(rod(40), &mut |s| {
            if let Some(stage) = &s.stage {
                if stages.last() != Some(&stage.index) {
                    stages.push(stage.index);
                }
            }
            true
        })
        .unwrap();
    // q x (L - x) / (2 k)
    for (i, t) in out.nodes.iter().enumerate() {
        let x = 5.0 * i as f64;
        assert!((t - 0.4 * x * (200.0 - x) / 100.0).abs() < 1e-10);
    }
    assert_eq!(stages.last(), Some(&1));
    place.assert_no_job_folder();
}

#[test]
fn a_large_field_travels_through_a_file_bit_by_bit() {
    let place = Place::new();
    let runner = place.runner();
    let handle = runner.submit(rod(1_000_000));
    until("it is over", || handle.is_finished());
    let end = handle.snapshot();
    assert_eq!(end.phase, Phase::Finished);
    assert!(end.fraction.unwrap() > 0.9, "{end:?}");
    // 8 MB: twice what fits into a message.
    let far = handle.wait().unwrap();
    let near = run_in_place(rod(1_000_000), &mut |_| true).unwrap();
    assert_eq!(far.nodes.len(), 1_000_001);
    assert!(far == near);
    place.assert_no_job_folder();
}

#[test]
fn a_refusal_carries_the_reason_of_the_job() {
    let place = Place::new();
    let e = place.runner().submit(rod(1)).wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Refused);
    assert!(e.detail.contains("two elements"), "{e}");
}

#[test]
fn cancel_stops_a_polite_job() {
    let place = Place::new();
    let runner = place.runner();
    let handle = runner.submit(place.trouble(Act::Polite));
    wait_for_pulse(&place, &handle);
    let asked = Instant::now();
    handle.cancel();
    assert_eq!(handle.wait().unwrap_err().kind, ErrorKind::Cancelled);
    assert!(asked.elapsed() < Duration::from_secs(3), "it was ended");
    place.assert_no_pulse();
    place.assert_no_job_folder();
}

#[test]
fn cancel_ends_a_job_that_does_not_listen_and_the_next_one_runs() {
    let place = Place::new();
    let runner = place.runner();
    let handle = runner.submit(place.trouble(Act::Deaf));
    let next = runner.submit(rod(10));
    wait_for_pulse(&place, &handle);
    assert_eq!(next.snapshot().phase, Phase::Queued);
    handle.cancel();
    assert_eq!(handle.wait().unwrap_err().kind, ErrorKind::Cancelled);
    place.assert_no_pulse();
    assert!(next.wait().is_ok());
    place.assert_no_job_folder();
}

#[test]
fn closing_the_runner_ends_its_worker_at_once() {
    let place = Place::new();
    let runner = place.runner();
    let handle = runner.submit(place.trouble(Act::Deaf));
    wait_for_pulse(&place, &handle);
    let closed = Instant::now();
    drop(runner);
    assert!(closed.elapsed() < Duration::from_secs(2));
    assert_eq!(handle.wait().unwrap_err().kind, ErrorKind::Cancelled);
    place.assert_no_pulse();
    place.assert_no_job_folder();
}

#[test]
fn a_panic_is_reported_with_its_text_and_place() {
    let e = fails(&Place::new(), Act::Panic);
    assert_eq!(e.kind, ErrorKind::Crashed);
    assert!(e.detail.contains("the matrix is not square"), "{e}");
    assert!(e.log.iter().any(|l| l.contains("jobs.rs")), "{:?}", e.log);
}

#[test]
fn a_process_that_just_ends_is_a_crash_with_its_code() {
    let e = fails(&Place::new(), Act::Exit);
    assert_eq!(e.kind, ErrorKind::Crashed);
    assert_eq!(e.detail, "exit code 42");
}

#[test]
fn a_lack_of_memory_is_named() {
    let e = fails(&Place::new(), Act::Memory);
    assert_eq!(e.kind, ErrorKind::OutOfMemory, "{e} {:?}", e.log);
}

#[test]
fn a_stack_overflow_ends_only_the_worker() {
    let e = fails(&Place::new(), Act::StackOverflow);
    assert_eq!(e.kind, ErrorKind::Crashed);
    assert!(e.detail.contains("overflow"), "{e}");
}

#[test]
fn a_line_on_the_standard_output_is_a_protocol_error() {
    let e = fails(&Place::new(), Act::Print);
    assert_eq!(e.kind, ErrorKind::Protocol);
    assert!(e.detail.contains("residual"), "{e}");
}

#[test]
fn a_line_on_the_standard_error_is_a_log_line() {
    let place = Place::new();
    let runner = place.runner();
    let handle = runner.submit(place.trouble(Act::Warn));
    until("it is over", || handle.is_finished());
    let log = handle.snapshot().log;
    assert!(log.iter().any(|l| l == "the mesh is coarse"), "{log:?}");
    assert_eq!(handle.wait().unwrap(), "warned");
}

#[test]
fn a_program_that_is_no_worker_is_recognised() {
    let place = Place::new();
    let runner = |mode: &str| Runner::new(Launch::Process(place.program().arg(mode)));
    let e = runner("garbage").submit(rod(10)).wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Protocol);
    assert!(e.detail.contains("Welcome"), "{e}");
    let e = runner("nothing").submit(rod(10)).wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Crashed);

    let missing = Program::at(place.0.join("missing")).folder(place.jobs());
    let e = Runner::new(Launch::Process(missing))
        .submit(rod(10))
        .wait()
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Start);
    assert!(e.detail.contains("missing"), "{e}");

    let nowhere = place.program().folder(place.0.join("nowhere"));
    let e = Runner::new(Launch::Process(nowhere))
        .submit(rod(10))
        .wait()
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Files);
    place.assert_no_job_folder();
}

#[test]
fn a_job_the_worker_does_not_know_is_named() {
    let place = Place::new();
    let e = place.runner().submit(Unknown).wait().unwrap_err();
    assert_eq!(e.kind, ErrorKind::Protocol);
    assert!(e.detail.contains("unknown"), "{e}");
}

#[test]
fn a_worker_ends_with_the_program_that_started_it() {
    let place = Place::new();
    let mut parent = Command::new(WORKER)
        .arg("parent")
        .arg(place.jobs())
        .arg(place.pulse())
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    until("the job works", || {
        std::fs::metadata(place.pulse()).is_ok_and(|m| m.len() > 2)
    });
    // Ended from outside: nothing of it can clean up.
    parent.kill().unwrap();
    parent.wait().unwrap();
    until("the worker cleaned up", || {
        std::fs::read_dir(place.jobs()).unwrap().next().is_none()
    });
    place.assert_no_pulse();
}
