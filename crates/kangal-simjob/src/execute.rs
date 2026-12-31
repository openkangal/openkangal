// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs a job on the calling thread and catches a panic: the common core of
//! the worker process and of running in place.
//! See `docs/design/simulation-jobs.md`.

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::error::{ErrorKind, Fault};
use crate::watch::Sink;
use crate::{Job, JobFailure, Watch};

pub(crate) fn execute<J: Job>(job: J, sink: &dyn Sink) -> Result<J::Output, Fault> {
    let watch = Watch::new(sink);
    let _stop = watch.install();
    // The job is moved in and gone after a panic: nothing half changed is
    // seen again.
    match catch_unwind(AssertUnwindSafe(|| job.run(&watch))) {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(JobFailure::Stopped)) => Err(Fault::cancelled()),
        Ok(Err(JobFailure::Refused(why))) => Err(Fault::new(ErrorKind::Refused, why)),
        Err(panic) => Err(Fault::new(ErrorKind::Crashed, panic_text(&*panic))),
    }
}

/// The message of a caught panic.
pub(crate) fn panic_text(panic: &(dyn Any + Send)) -> String {
    if let Some(s) = panic.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = panic.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic without a message".to_owned()
    }
}
