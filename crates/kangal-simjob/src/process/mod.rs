// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running a job in a worker process: the program started again with a
//! hidden argument. The parent's side is `supervise.rs`, the worker's
//! `worker.rs`; they talk through the messages of `message.rs` over the
//! worker's standard input and output.
//! See `docs/design/simulation-jobs.md`.

mod ending;
mod folder;
mod lines;
mod message;
mod room;
mod started;
mod supervise;
mod worker;

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

pub use room::Room;
pub(crate) use supervise::supervise;
pub use worker::{is_worker, serve_if_asked, Registry};

/// The first argument of a worker; the folder of the job follows it.
pub const WORKER_ARGUMENT: &str = "--kangal-job-worker";

/// The program to start as a worker.
#[derive(Clone, Debug)]
pub struct Program {
    /// None: this program.
    path: Option<PathBuf>,
    args: Vec<OsString>,
    folder: PathBuf,
    /// Its jobs come from somebody else.
    room: Option<Room>,
}

impl Program {
    /// This program again.
    pub fn this() -> Program {
        Program {
            path: None,
            args: Vec::new(),
            folder: std::env::temp_dir(),
            room: None,
        }
    }

    /// Another program that calls [`serve_if_asked`].
    pub fn at(path: impl Into<PathBuf>) -> Program {
        Program {
            path: Some(path.into()),
            ..Program::this()
        }
    }

    /// Adds an argument after those of the worker.
    pub fn arg(mut self, arg: impl Into<OsString>) -> Program {
        self.args.push(arg.into());
        self
    }

    /// Where the private folder of each job is made, instead of the
    /// temporary folder of the system. It must exist.
    pub fn folder(mut self, folder: impl Into<PathBuf>) -> Program {
        self.folder = folder.into();
        self
    }

    /// Each worker runs in a closed room of these limits, or not at all.
    pub fn closed(mut self, room: Room) -> Program {
        self.room = Some(room);
        self
    }

    fn executable(&self) -> io::Result<PathBuf> {
        match &self.path {
            Some(path) => Ok(path.clone()),
            // The running image itself, also after an update replaced the file.
            None if cfg!(target_os = "linux") => Ok("/proc/self/exe".into()),
            None => std::env::current_exe(),
        }
    }

    /// Removes what was left when both a program and its worker were ended
    /// from outside: old folders, and what a closed room leaves on Windows.
    pub fn clean(&self) {
        room::clean(&self.folder);
        folder::remove_old(&self.folder, folder::OLD);
    }
}
