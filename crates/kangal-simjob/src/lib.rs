// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs a computation in a process of its own, with progress, Cancel and a report of a crash.
//!
//! The crate knows nothing about what is computed. A computation is a
//! [`Job`]; a [`Runner`] runs jobs one after another, each in a worker: the
//! same program started again with a hidden argument, which the program's
//! `main` hands to [`serve_if_asked`] before anything else. In the browser,
//! where there are no processes, the same calls run the job in place.
//!
//! Design note: `docs/design/simulation-jobs.md`.

mod codec;
#[cfg(not(target_arch = "wasm32"))]
mod elsewhere;
mod error;
mod example;
mod execute;
mod job;
#[cfg(not(target_arch = "wasm32"))]
mod process;
mod runner;
mod shared;
mod snapshot;
mod watch;

pub use codec::{CodecError, Decoder, Encoder};
#[cfg(not(target_arch = "wasm32"))]
pub use elsewhere::{compute, Elsewhere, Seen};
pub use error::{ErrorKind, JobError};
pub use example::{HeatedRod, RodTemperature};
pub use job::{Job, JobFailure};
#[cfg(not(target_arch = "wasm32"))]
pub use process::{is_worker, serve_if_asked, Program, Registry, Room, WORKER_ARGUMENT};
pub use runner::{run_in_place, Handle, Launch, Runner, Waker};
pub use snapshot::{Phase, Snapshot, Stage};
pub use watch::{stop_asked, StopInstalled, Watch};
