// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies held against the same ones computed over the border to a worker
//! (docs/design/simulation-jobs.md, "A study in the worker"): everything goes
//! there as bytes and comes back so, in this process.
//!
//! With `OPENKANGAL_TEST_APART=1` in the environment that is done with every
//! study any test of the program computes, so a new kind is looked at as soon
//! as it has a test of its own.

use kangal_commands::analysis_apart::{Answer, StudyJob, WITNESS};
use kangal_core::analysis::Solution;
use kangal_core::analysis_fields::Fields;
use kangal_simjob::{run_in_place, Decoder, Encoder, Job, JobError};
use std::cell::Cell;

/// `job` as a worker gets it and gives it back.
pub(crate) fn over_the_border(job: StudyJob) -> Result<Answer, JobError> {
    let mut there = Encoder::new();
    job.encode(&mut there).unwrap();
    let there = there.finish();
    let mut from = Decoder::new(&there);
    let job = StudyJob::decode(&mut from).unwrap();
    from.finish().unwrap();
    let answer = run_in_place(job, &mut |_| true)?;
    let mut back = Encoder::new();
    StudyJob::encode_output(&answer, &mut back).unwrap();
    let back = back.finish();
    let mut from = Decoder::new(&back);
    let answer = StudyJob::decode_output(&mut from).unwrap();
    from.finish().unwrap();
    Ok(answer)
}

thread_local! {
    static WATCHED: Cell<bool> = const { Cell::new(false) };
}

/// `test`, with every study it computes held against the one over the border;
/// `least`: so many there must be.
pub(crate) fn watched(least: usize, test: impl FnOnce()) {
    WATCHED.set(true);
    let before = SEEN.get();
    test();
    WATCHED.set(false);
    let seen = SEEN.get() - before;
    assert!(seen >= least, "{seen} studies were looked at");
}

thread_local! {
    static SEEN: Cell<usize> = const { Cell::new(0) };
}

fn look(job: StudyJob, here: Option<(&Solution, &Fields)>) {
    if !WATCHED.get() && std::env::var_os("OPENKANGAL_TEST_APART").is_none() {
        return;
    }
    SEEN.set(SEEN.get() + 1);
    let there = over_the_border(job).unwrap_or_else(|e| panic!("over the border: {e}"));
    match (there.outcome, here) {
        (Ok((solution, fields)), Some((own, own_fields))) => {
            assert_eq!(&solution, own);
            assert!(*fields == *own_fields, "the fields differ");
        }
        (Err(_), None) => {}
        (Ok(_), None) => panic!("only there is a solution"),
        (Err(why), Some(_)) => panic!("only here is a solution: {}", why.text),
    }
}

/// Before the first test, as `install_for_tests` does it.
#[used]
#[cfg_attr(windows, link_section = ".CRT$XCU")]
#[cfg_attr(target_vendor = "apple", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(all(unix, not(target_vendor = "apple")), link_section = ".init_array")]
static WATCH: extern "C" fn() = {
    extern "C" fn watch() {
        let _ = WITNESS.set(look);
    }
    watch
};
