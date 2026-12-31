// SPDX-License-Identifier: AGPL-3.0-or-later
//! The worker's side: takes one job from the standard input, runs it and
//! answers on the standard output. A closed standard input means that the
//! program is gone, and the worker ends itself.
//! See `docs/design/simulation-jobs.md`.

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::folder::{self, Which};
use super::message::{Message, BUILD};
use super::room::{self, Room};
use super::WORKER_ARGUMENT;
use crate::error::{ErrorKind, Fault};
use crate::execute::execute;
use crate::snapshot::Note;
use crate::watch::Sink;
use crate::{Decoder, Encoder, Job};

/// The exit code of a worker whose program is gone.
const ORPHAN: i32 = 3;
/// The exit code of a worker that got no order it understands.
const NO_ORDER: u8 = 2;

/// The stack of the thread a job runs on. Only what is used costs memory;
/// the main thread of Windows has 1 MiB.
const STACK: usize = 64 << 20;

type Run = fn(&[u8], &dyn Sink) -> Result<Vec<u8>, Fault>;

/// The jobs a worker can run.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    jobs: BTreeMap<&'static str, Run>,
    only_in_a_room: bool,
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// The worker takes no job unless it is in a closed room, whoever started
    /// it and with what.
    pub fn only_in_a_room(mut self) -> Registry {
        self.only_in_a_room = true;
        self
    }

    /// Adds the job `J`.
    ///
    /// # Panics
    /// When a job of that name is there already.
    pub fn with<J: Job>(mut self) -> Registry {
        let before = self.jobs.insert(J::NAME, run_encoded::<J>);
        assert!(before.is_none(), "two jobs are named {}", J::NAME);
        self
    }
}

fn run_encoded<J: Job>(input: &[u8], sink: &dyn Sink) -> Result<Vec<u8>, Fault> {
    let unfit = |what: &str, e: crate::CodecError| {
        Fault::new(ErrorKind::Protocol, format!("{what} of {}: {e}", J::NAME))
    };
    let mut from = Decoder::new(input);
    let job = J::decode(&mut from).map_err(|e| unfit("input", e))?;
    from.finish().map_err(|e| unfit("input", e))?;
    let output = execute(job, sink)?;
    let mut to = Encoder::new();
    J::encode_output(&output, &mut to).map_err(|e| unfit("output", e))?;
    Ok(to.finish())
}

/// Was this program started as a worker?
pub fn is_worker() -> bool {
    std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == WORKER_ARGUMENT)
}

/// Runs as a worker when the program was started as one, and gives the exit
/// code `main` should return. `main` calls this before anything else: before
/// a window, a log or a line on the standard output.
pub fn serve_if_asked(jobs: &Registry) -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != WORKER_ARGUMENT {
        return None;
    }
    let folder = PathBuf::from(args.next().unwrap_or_default());
    Some(serve(jobs, folder))
}

/// Sends a message to the program. An error means it is gone, which the
/// thread at the standard input sees too.
fn answer(message: &Message) -> io::Result<()> {
    message.write(&mut io::stdout().lock())
}

struct Reports {
    stop: Arc<AtomicBool>,
}

impl Sink for Reports {
    fn note(&self, note: Note) {
        if answer(&Message::Note(note)).is_err() {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    fn stop(&self) -> &Arc<AtomicBool> {
        &self.stop
    }
}

fn serve(jobs: &Registry, folder: PathBuf) -> ExitCode {
    // Started by hand with another folder: its files are not ours to read,
    // write or remove.
    if !folder::is_job(&folder) {
        return ExitCode::from(NO_ORDER);
    }
    if answer(&Message::Hello(BUILD.to_owned())).is_err() {
        folder::remove(&folder);
        return ExitCode::from(NO_ORDER);
    }
    // Before a byte of the job is read, and before there is a second thread.
    let closed = Room::asked(std::env::args_os()).and_then(|room| match room {
        Some(room) => room::enter(&room, &folder),
        None if jobs.only_in_a_room => Err("it was started without one".into()),
        None => Ok(()),
    });
    if let Err(why) = closed {
        let _ = answer(&Message::Refused(format!("no closed room for it: {why}")));
        return ExitCode::from(NO_ORDER);
    }
    let (name, input) = match Message::read(&mut io::stdin().lock()) {
        Ok(Some(Message::Start { job, input })) => (job, input),
        Ok(None) => {
            // The program is gone already.
            folder::remove(&folder);
            return ExitCode::from(NO_ORDER);
        }
        other => {
            let what = match other {
                Err(e) => e.to_string(),
                Ok(_) => "the first order was no start".to_owned(),
            };
            let _ = answer(&Message::Unfit(what));
            return ExitCode::from(NO_ORDER);
        }
    };

    let stop = Arc::new(AtomicBool::new(false));
    let over = Arc::new(AtomicBool::new(false));
    watch_program(folder.clone(), stop.clone(), over.clone());

    let last = run(jobs, &name, input, &folder, Reports { stop });
    // From here on a closed input is the normal end.
    over.store(true, Ordering::SeqCst);
    let sent = answer(&last);
    let _ = io::stderr().flush();
    match sent {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            folder::remove(&folder);
            ExitCode::from(NO_ORDER)
        }
    }
}

/// Reads orders on a thread of its own. When the input ends the program was
/// closed or ended, and the worker follows, wherever the job is.
fn watch_program(folder: PathBuf, stop: Arc<AtomicBool>, over: Arc<AtomicBool>) {
    let watch = move || {
        while let Ok(Some(order)) = Message::read(&mut io::stdin().lock()) {
            if order == Message::Cancel {
                stop.store(true, Ordering::SeqCst);
            }
        }
        if !over.load(Ordering::SeqCst) {
            folder::remove(&folder);
            std::process::exit(ORPHAN);
        }
    };
    // Without this thread the worker could be left behind: rather panic.
    std::thread::Builder::new()
        .name("job orders".into())
        .spawn(watch)
        .expect("the thread that watches the program");
}

/// Runs the job and gives the last message.
fn run(
    jobs: &Registry,
    name: &str,
    input: super::message::Payload,
    folder: &Path,
    reports: Reports,
) -> Message {
    let Some(run) = jobs.jobs.get(name) else {
        return Message::Unfit(format!("the job {name:?} is not known to the worker"));
    };
    let input = match folder::load(folder, Which::Input, input) {
        Ok(input) => input,
        Err(e) => return Message::Files(e.to_string()),
    };
    let outcome = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("job".into())
            .stack_size(STACK)
            .spawn_scoped(scope, || run(&input, &reports))
            .map(|thread| {
                // A panic outside the job itself: while reading its input or
                // writing its output.
                thread.join().unwrap_or_else(|p| {
                    Err(Fault::new(
                        ErrorKind::Crashed,
                        crate::execute::panic_text(&*p),
                    ))
                })
            })
    });
    let output = match outcome {
        Ok(Ok(output)) => output,
        Ok(Err(fault)) => {
            return match fault.kind {
                ErrorKind::Cancelled => Message::Stopped,
                ErrorKind::Refused => Message::Refused(fault.detail),
                ErrorKind::Crashed => Message::Panicked(fault.detail),
                _ => Message::Unfit(fault.detail),
            }
        }
        Err(e) => return Message::Unfit(format!("no thread for the job: {e}")),
    };
    match folder::store(folder, Which::Output, output) {
        Ok(payload) => Message::Done(payload),
        Err(e) => Message::Files(e.to_string()),
    }
}
