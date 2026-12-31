// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program's side of a worker: starts it, passes on what it reports,
//! asks it to stop, ends it when it does not, and turns every way it can
//! fail into a [`Fault`]. See `docs/design/simulation-jobs.md`.

use std::ffi::OsString;
use std::io::Read;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};

use super::ending::{self, Ending};
use super::folder::{self, JobFolder, Which};
use super::lines::LineCutter;
use super::message::{Message, Payload, ReadError, BUILD};
use super::room::{self, Walls, ROOM_ARGUMENT};
use super::started::{Process, Started};
use super::{Program, Room, WORKER_ARGUMENT};
use crate::error::{ErrorKind, Fault};
use crate::snapshot::{LogTail, Note};
use crate::watch::Sink;

/// How long a wait lasts before the flags are looked at again.
const TICK: Duration = Duration::from_millis(50);
/// A worker says hello within this time, or it is no worker.
const HELLO: Duration = Duration::from_secs(30);
/// How long a worker may go on after it was asked to stop.
const GRACE: Duration = Duration::from_secs(3);
/// How long a worker may take to end after its last message.
const EXIT: Duration = Duration::from_secs(5);
/// How often the memory of a worker is looked at where the system has no
/// limit of its own.
const WEIGH: Duration = Duration::from_millis(200);
/// Events that may wait: a worker that reports faster has to wait itself.
const EVENTS: usize = 256;

/// What the threads that read from the worker saw.
enum Event {
    Message(Message),
    /// The standard output ended, or brought no message.
    OutputEnd(Option<ReadError>),
    /// A line of the standard error, and its end.
    Line(String),
    LinesEnd,
}

/// The process this file started. Whatever happens, it does not outlive
/// this value; only this very process is ended, through its own handle.
struct Worker {
    child: Process,
    /// What it may use, and since when it runs.
    room: Option<Room>,
    since: Instant,
    events: Receiver<Event>,
    /// Dropping it closes the worker's standard input.
    orders: Option<Sender<Message>>,
    errors: LogTail,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.orders = None;
        self.child.end();
    }
}

/// Runs the job `name` on `input` in a worker and gives its output.
/// `closing` ends the worker at once.
pub(crate) fn supervise(
    program: &Program,
    name: &str,
    input: Vec<u8>,
    sink: &dyn Sink,
    closing: &AtomicBool,
) -> Result<Vec<u8>, Fault> {
    let files = |e: std::io::Error| Fault::new(ErrorKind::Files, e.to_string());
    // Declared before the worker, so it is removed after the worker ended.
    let folder = JobFolder::create(&program.folder).map_err(files)?;
    // Before anything is in the folder, and gone after the worker too.
    let walls = program.room.as_ref();
    let walls = walls
        .map(|room| Walls::make(room, folder.path()))
        .transpose();
    let walls = walls.map_err(|e| {
        let why = format!("no closed room could be made for it: {e}");
        Fault::new(ErrorKind::Refused, why)
    })?;
    let input = folder::store(folder.path(), Which::Input, input).map_err(files)?;
    let mut worker = start(program, walls.as_ref(), &folder)
        .map_err(|e| Fault::new(ErrorKind::Start, format!("{}: {e}", program_name(program))))?;
    sink.process(worker.child.id());
    worker.order(Message::Start {
        job: name.to_owned(),
        input,
    });
    let output = worker.follow(sink, closing)?;
    let bytes = folder::load(folder.path(), Which::Output, output).map_err(files)?;
    // It has nothing left to do; the drop ends it if it hangs.
    worker.end(sink, EXIT);
    Ok(bytes)
}

fn program_name(program: &Program) -> String {
    match &program.path {
        Some(path) => path.display().to_string(),
        None => "this program".to_owned(),
    }
}

fn start(program: &Program, walls: Option<&Walls>, folder: &JobFolder) -> std::io::Result<Worker> {
    let path = program.executable()?;
    let mut args: Vec<OsString> = vec![WORKER_ARGUMENT.into(), folder.path().into()];
    args.extend(program.args.iter().cloned());
    let started = match (walls, &program.room) {
        (Some(walls), Some(room)) => {
            args.extend([ROOM_ARGUMENT.into(), room.text().into()]);
            walls.start(path.as_os_str(), &args, folder.path())?
        }
        _ => {
            let mut command = Command::new(path);
            command.args(args);
            Started::by(command)?
        }
    };
    let (send, events) = sync_channel(EVENTS);
    let (orders, to_send) = channel::<Message>();
    // From here on the drop ends the process, also when a thread fails.
    let worker = Worker {
        child: started.process,
        room: program.room,
        since: Instant::now(),
        events,
        orders: Some(orders),
        errors: LogTail::default(),
    };
    let (mut stdin, stdout, stderr) = (started.input, started.output, started.errors);
    // Threads of their own: a pipe can block as long as the worker likes.
    // They end with the pipes, that is with the worker.
    let thread = |name: &str| std::thread::Builder::new().name(name.into());
    thread("job orders").spawn(move || {
        for order in to_send {
            if order.write(&mut stdin).is_err() {
                // The worker is gone; its output tells why.
                return;
            }
        }
    })?;
    let lines = send.clone();
    thread("job messages").spawn(move || read_messages(stdout, &send))?;
    thread("job errors").spawn(move || read_lines(stderr, &lines))?;
    Ok(worker)
}

fn read_messages(mut from: impl Read, to: &SyncSender<Event>) {
    loop {
        let event = match Message::read(&mut from) {
            Ok(Some(m)) => Event::Message(m),
            Ok(None) => Event::OutputEnd(None),
            Err(e) => Event::OutputEnd(Some(e)),
        };
        let last = matches!(event, Event::OutputEnd(_));
        if to.send(event).is_err() || last {
            return;
        }
    }
}

fn read_lines(mut from: impl Read, to: &SyncSender<Event>) {
    let mut cutter = LineCutter::default();
    let mut buffer = [0; 4096];
    let mut send = |line| {
        // Nobody listens any more: read on, so the worker is not blocked.
        let _ = to.send(Event::Line(line));
    };
    loop {
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => cutter.add(&buffer[..n], &mut send),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    cutter.end(&mut send);
    let _ = to.send(Event::LinesEnd);
}

impl Worker {
    fn order(&self, message: Message) {
        if let Some(orders) = &self.orders {
            // An error means the worker is gone; its output tells why.
            let _ = orders.send(message);
        }
    }

    fn line(&mut self, line: String, sink: &dyn Sink) {
        self.errors.push(line.clone());
        sink.note(Note::Log(line));
    }

    /// Passes on what the worker reports until it has an output or failed.
    fn follow(&mut self, sink: &dyn Sink, closing: &AtomicBool) -> Result<Payload, Fault> {
        let started = Instant::now();
        let mut weighed = started;
        let mut greeted = false;
        let mut asked: Option<Instant> = None;
        // The process was seen ended; what it wrote may still be on its way.
        let mut gone = false;
        loop {
            if closing.load(Ordering::SeqCst) {
                return Err(Fault::cancelled());
            }
            if let Some(fault) = self.takes_too_much(&mut weighed) {
                return Err(fault);
            }
            match asked {
                None if sink.stop().load(Ordering::SeqCst) => {
                    self.order(Message::Cancel);
                    asked = Some(Instant::now());
                }
                Some(since) if since.elapsed() > GRACE => return Err(Fault::cancelled()),
                _ => {}
            }
            if !greeted && started.elapsed() > HELLO {
                return Err(Fault::new(
                    ErrorKind::Protocol,
                    "the process did not answer; it may not be a worker",
                ));
            }
            let event = match self.events.recv_timeout(TICK) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) if gone => return Err(self.ended(sink)),
                Err(RecvTimeoutError::Timeout) => {
                    gone = self.child.ended().is_some();
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.ended(sink)),
            };
            let message = match event {
                Event::Message(message) => message,
                Event::Line(line) => {
                    self.line(line, sink);
                    continue;
                }
                Event::LinesEnd => continue,
                Event::OutputEnd(Some(ReadError::Garbage(what))) => {
                    return Err(Fault::new(ErrorKind::Protocol, what));
                }
                // Ended, also in the middle of a message.
                Event::OutputEnd(_) => return Err(self.ended(sink)),
            };
            let fault = |kind, why| Err(Fault::new(kind, why));
            match message {
                Message::Hello(build) if build == BUILD => greeted = true,
                Message::Hello(build) => {
                    return fault(
                        ErrorKind::Protocol,
                        format!(
                            "the program file is version {build}, this program is {BUILD}; \
                             start it again"
                        ),
                    );
                }
                _ if !greeted => {
                    return fault(ErrorKind::Protocol, "no greeting came first".into());
                }
                Message::Note(note) => sink.note(note),
                Message::Done(output) => return Ok(output),
                Message::Stopped => return Err(Fault::cancelled()),
                Message::Refused(why) => return fault(ErrorKind::Refused, why),
                Message::Panicked(why) => {
                    // The place of the panic is on the standard error.
                    self.end(sink, EXIT);
                    return fault(ErrorKind::Crashed, why);
                }
                Message::Unfit(why) => return fault(ErrorKind::Protocol, why),
                Message::Files(why) => return fault(ErrorKind::Files, why),
                Message::Start { .. } | Message::Cancel => {
                    return fault(ErrorKind::Protocol, "an order from the worker".into());
                }
            }
        }
    }

    /// In a closed room: is its time up, or has it more memory than it may?
    fn takes_too_much(&self, weighed: &mut Instant) -> Option<Fault> {
        let room = self.room.as_ref()?;
        if self.since.elapsed() > room.time {
            let hours = room.time.as_secs_f64() / 3600.0;
            let why = format!("it took longer than the {hours:.1} h allowed there");
            return Some(Fault::new(ErrorKind::Refused, why));
        }
        if weighed.elapsed() < WEIGH {
            return None;
        }
        *weighed = Instant::now();
        let has = room::memory_of(self.child.id())?;
        (has > room.memory).then(|| {
            let why = format!("it wanted more than the {} MB allowed", room.memory >> 20);
            Fault::new(ErrorKind::OutOfMemory, why)
        })
    }

    /// The fault of a worker that ended without an answer.
    fn ended(&mut self, sink: &dyn Sink) -> Fault {
        let ending = self.end(sink, EXIT);
        ending::fault(ending, &self.errors.lines())
    }

    /// Waits until the process ended and its last lines came, at most
    /// `limit`.
    fn end(&mut self, sink: &dyn Sink, limit: Duration) -> Option<Ending> {
        self.orders = None;
        let until = Instant::now() + limit;
        let mut status = None;
        let mut lines_ended = false;
        while Instant::now() < until {
            match self.events.recv_timeout(TICK) {
                Ok(Event::Line(line)) => self.line(line, sink),
                Ok(Event::LinesEnd) => lines_ended = true,
                Ok(_) => {}
                Err(e) => {
                    // Nothing more comes, or nothing did for a while.
                    if status.is_some() {
                        break;
                    }
                    if e == RecvTimeoutError::Disconnected {
                        std::thread::sleep(TICK / 10);
                    }
                }
            }
            if status.is_none() {
                status = self.child.ended();
            }
            if status.is_some() && lines_ended {
                break;
            }
        }
        status
    }
}
