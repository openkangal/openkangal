// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study computed in a process of its own, so that a fault of the solver
//! or a lack of memory ends that process and not the program with the
//! documents (docs/design/simulation-jobs.md, "A study in the worker").
//! Every kind goes there; what crosses the border is in [`job`], the worker's
//! side in [`work`].

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod computers;
#[cfg(target_arch = "wasm32")]
#[path = "no_computers.rs"]
pub(crate) mod computers;
#[cfg(not(target_arch = "wasm32"))]
mod fits;
mod job;
mod listed;
mod told;
mod work;

#[cfg(not(target_arch = "wasm32"))]
pub use computers::{
    close as stop_computing_for_others, computed_for, is_for_others, keep_in as keep_computers_in,
};
pub use job::{Answer, Failed, Given, StudyJob};
#[cfg(not(target_arch = "wasm32"))]
pub use kangal_simjob::is_worker;
pub use listed::put_into_list;

use crate::analysis::{Basis, Solution, Study};
use crate::analysis_fields::Fields;
use crate::i18n::{tr, Lang};
use crate::options::computing::APART;
use crate::options::Options;
use crate::progress;
use kangal_simjob::{ErrorKind, JobError, Launch, Runner, Snapshot, Stage};
use std::sync::OnceLock;

pub const TEXTS: &[(&str, &str, &str)] = &[
    (
        "err_job_crashed",
        "The computation ended unexpectedly ({}). Your documents are as they were.",
        "",
    ),
    ("run_no_study", "the study is not there any more", ""),
    (
        "err_job_memory",
        "The computation ran out of memory. Larger elements need less, and so does a smaller value under Tools > Options > Analysis > Memory for the equations.",
        "",
    ),
];

/// How workers are started; nothing while the program has not said that it
/// can be one.
static LAUNCH: OnceLock<Launch> = OnceLock::new();

/// Computes and gives the exit code when this program was started as a
/// worker. Else studies may be computed in workers from now on. A program
/// calls it at its start, after its commands are installed and before it
/// writes anything to the standard output; one that does not computes
/// everything itself.
#[cfg(not(target_arch = "wasm32"))]
pub fn serve_if_asked() -> Option<std::process::ExitCode> {
    let mut jobs = kangal_simjob::Registry::new().with::<StudyJob>();
    // Those run foreign code from a file: never for another computer.
    jobs = match computers::is_for_others() {
        true => jobs.only_in_a_room(),
        false => jobs
            .with::<kangal_packed::worker::RunPackage>()
            .with::<kangal_blocks::worker::RunDiagram>(),
    };
    let code = kangal_simjob::serve_if_asked(&jobs);
    if code.is_none() {
        LAUNCH.get_or_init(Launch::usual);
    }
    code
}

/// Studies are computed by `program` from now on, for a test program, which is
/// none that could be started as a worker.
#[doc(hidden)]
#[cfg(not(target_arch = "wasm32"))]
pub fn compute_with(program: kangal_simjob::Program) {
    LAUNCH.get_or_init(|| Launch::Process(program));
}

/// How a worker is started; `None` in the browser and in a program that never
/// said it can be one.
fn launch() -> Option<Launch> {
    LAUNCH.get().cloned()
}

/// Is `study` to be computed in a worker? Every kind can be; one of typed
/// numbers alone is done before a process has begun.
pub(crate) fn is_wanted(options: &Options, study: &Study) -> bool {
    launch().is_some() && options.flag(&APART) && study.kind.about().basis != Basis::Numbers
}

/// Sees every study computed in place, as a job that could have gone to a
/// worker, with what came of it; `None`: it failed.
pub type Witness = fn(StudyJob, Option<(&Solution, &Fields)>);

/// For tests: whatever a test program computes can be held against what
/// comes over the border, so that no kind of study is left out.
#[doc(hidden)]
pub static WITNESS: OnceLock<Witness> = OnceLock::new();

/// How a study in a worker ended.
pub(crate) enum Went {
    Done(Box<Answer>),
    /// The worker is gone; why, in words.
    Failed(Failed),
    Stopped,
    /// There is no worker, or it does not understand: to be computed in
    /// place.
    Here,
}

/// Computes `job` in a worker and waits for it, with the progress and the
/// Cancel of this thread; `before`: the stages of the run that come before
/// those of the study.
pub(crate) fn compute(job: StudyJob, before: usize, lang: Lang) -> Went {
    let Some(launch) = launch() else {
        return Went::Here;
    };
    let mut told: Option<Stage> = None;
    let mut last = None;
    let mut follow = |now: &Snapshot| {
        if now.stage.is_none() || now.stage == told {
            return !progress::cancelled();
        }
        told = now.stage.clone();
        told.as_ref().is_none_or(|s| {
            let (feature, part) = told::unpacked(&s.name);
            let own = Some((s.index, feature.to_owned()));
            // The steps inside it are no new beginning.
            let goes_on = own == last || progress::feature(before + s.index as usize, feature);
            last = own;
            part.into_iter().for_each(progress::inside);
            goes_on && !progress::cancelled()
        })
    };
    match Runner::new(launch).run(job, &mut follow) {
        Ok(answer) => Went::Done(Box::new(answer)),
        Err(why) => ended(&why, |key| tr(lang, key).to_owned()),
    }
}

/// What a worker that gave nothing means for the study; `say` has the text
/// of a key.
fn ended(why: &JobError, say: impl Fn(&str) -> String) -> Went {
    if why.kind == ErrorKind::Cancelled {
        return Went::Stopped;
    }
    log::warn!(target: "kangal_core::analysis", "the worker gave nothing: {why}");
    for line in &why.log {
        log::warn!(target: "kangal_core::analysis", "worker: {line}");
    }
    match why.kind {
        // Here it would take the program with it.
        ErrorKind::Crashed | ErrorKind::OutOfMemory => Went::Failed(Failed {
            text: say(why.kind.key()).replace("{}", &why.detail),
            is_limit: why.kind == ErrorKind::OutOfMemory,
        }),
        _ => Went::Here,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(kind: ErrorKind) -> Went {
        let why = JobError {
            kind,
            detail: "exit code 9".into(),
            stage: None,
            log: Vec::new(),
        };
        // The crate's own texts: no program has installed them here.
        let say = |key: &str| {
            let own = TEXTS.iter().find(|t| t.0 == key);
            own.expect("a text").1.to_owned()
        };
        ended(&why, say)
    }

    /// What would end the program is not tried again inside it; what only
    /// keeps the worker from starting is.
    #[test]
    fn a_crash_fails_the_study_and_a_missing_worker_does_not() {
        for (kind, limit) in [(ErrorKind::Crashed, false), (ErrorKind::OutOfMemory, true)] {
            let Went::Failed(why) = end(kind) else {
                panic!("{kind:?}");
            };
            assert_eq!(why.is_limit, limit);
            assert_eq!(why.text.contains("exit code 9"), !limit, "{}", why.text);
        }
        for kind in [
            ErrorKind::Start,
            ErrorKind::Protocol,
            ErrorKind::Files,
            ErrorKind::Refused,
        ] {
            assert!(matches!(end(kind), Went::Here), "{kind:?}");
        }
        assert!(matches!(end(ErrorKind::Cancelled), Went::Stopped));
    }
}
