// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a job can fail, with where it stood when it did.
//! See `docs/design/simulation-jobs.md`.

use std::fmt;

use crate::Stage;

/// The kinds of failure a caller may treat differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Cancel was asked for, or the runner was closed.
    Cancelled,
    /// The job itself gave the reason.
    Refused,
    /// The worker could not be started.
    Start,
    /// The computation ended unexpectedly.
    Crashed,
    /// The computation needed more memory than there was.
    OutOfMemory,
    /// The worker and the program did not understand each other.
    Protocol,
    /// A temporary file could not be written or read.
    Files,
}

impl ErrorKind {
    /// The key of its line in the text tables of the front end.
    pub fn key(self) -> &'static str {
        match self {
            ErrorKind::Cancelled => "err_job_cancelled",
            ErrorKind::Refused => "err_job_refused",
            ErrorKind::Start => "err_job_start",
            ErrorKind::Crashed => "err_job_crashed",
            ErrorKind::OutOfMemory => "err_job_memory",
            ErrorKind::Protocol => "err_job_protocol",
            ErrorKind::Files => "err_job_files",
        }
    }
}

/// Why a job gave no output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobError {
    pub kind: ErrorKind,
    /// The reason in detail, in English; empty for Cancelled.
    pub detail: String,
    /// The last stage the job reported.
    pub stage: Option<Stage>,
    /// The last lines of its log.
    pub log: Vec<String>,
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            ErrorKind::Cancelled => "the computation was cancelled",
            ErrorKind::Refused => "the computation gave no result",
            ErrorKind::Start => "the computation could not be started",
            ErrorKind::Crashed => "the computation ended unexpectedly",
            ErrorKind::OutOfMemory => "the computation ran out of memory",
            ErrorKind::Protocol => "the computation answered with something unknown",
            ErrorKind::Files => "a temporary file of the computation failed",
        })?;
        if let Some(stage) = &self.stage {
            write!(f, " (stage {})", stage.name)?;
        }
        if !self.detail.is_empty() {
            write!(f, ": {}", self.detail)?;
        }
        Ok(())
    }
}

impl std::error::Error for JobError {}

/// A failure before the last stage and the log are added to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    pub kind: ErrorKind,
    pub detail: String,
}

impl Fault {
    pub fn new(kind: ErrorKind, detail: impl Into<String>) -> Fault {
        Fault {
            kind,
            detail: detail.into(),
        }
    }

    pub fn cancelled() -> Fault {
        Fault::new(ErrorKind::Cancelled, "")
    }
}
