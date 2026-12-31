// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs jobs one after another, each in a worker process, or in place where
//! there are no processes. See `docs/design/simulation-jobs.md`.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use crate::execute::execute;
use crate::shared::Shared;
use crate::snapshot::Note;
use crate::watch::Sink;
use crate::{Job, JobError, Snapshot};

#[cfg(not(target_arch = "wasm32"))]
use native::Queue;

/// Called after every change of a job, from the thread that saw it: it
/// should only ask for a repaint. It must not drop the [`Runner`].
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Where jobs run.
#[derive(Clone, Debug)]
pub enum Launch {
    /// In a worker process.
    #[cfg(not(target_arch = "wasm32"))]
    Process(crate::Program),
    /// On another computer.
    #[cfg(not(target_arch = "wasm32"))]
    Elsewhere(Arc<dyn crate::Elsewhere>),
    /// In this process: on a thread of the runner, in the browser on the
    /// calling thread. A crash of the job is then a crash of the program,
    /// except for a panic.
    InPlace,
}

impl Launch {
    /// What the platform offers: this program again as a worker (its `main`
    /// calls [`crate::serve_if_asked`]), in the browser in place.
    pub fn usual() -> Launch {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Launch::Process(crate::Program::this())
        }
        #[cfg(target_arch = "wasm32")]
        {
            Launch::InPlace
        }
    }
}

/// Runs jobs one at a time, in the order they came. Dropping it cancels
/// what waits and ends the worker that runs.
pub struct Runner {
    waker: Option<Waker>,
    #[cfg(not(target_arch = "wasm32"))]
    queue: Queue,
}

impl Runner {
    pub fn new(launch: Launch) -> Runner {
        Runner::build(launch, None)
    }

    /// A runner that calls `waker` after every change of one of its jobs.
    pub fn with_waker(launch: Launch, waker: Waker) -> Runner {
        Runner::build(launch, Some(waker))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build(launch: Launch, waker: Option<Waker>) -> Runner {
        Runner {
            waker,
            queue: Queue::new(launch),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn build(launch: Launch, waker: Option<Waker>) -> Runner {
        // The one way there is in the browser.
        let Launch::InPlace = launch;
        Runner { waker }
    }

    /// Puts a job at the end of the queue. In the browser it is run before
    /// this returns; use [`Runner::run`] there to show its progress.
    pub fn submit<J: Job>(&self, job: J) -> Handle<J::Output> {
        let shared = Arc::new(Shared::new(self.waker.clone()));
        #[cfg(not(target_arch = "wasm32"))]
        self.queue.push(job, &shared);
        #[cfg(target_arch = "wasm32")]
        if shared.begin() {
            shared.finish(execute(job, &*shared));
        }
        Handle { shared }
    }

    /// Runs a job and waits for it. `follow` is called on this thread with
    /// where the job stands, after changes and (not in the browser) at
    /// least some twenty times a second; it answers whether to go on.
    pub fn run<J: Job>(
        &self,
        job: J,
        follow: &mut (dyn FnMut(&Snapshot) -> bool + Send),
    ) -> Result<J::Output, JobError> {
        #[cfg(target_arch = "wasm32")]
        {
            run_in_place(job, follow)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let handle = self.submit(job);
            loop {
                let now = handle.shared.wait_change(native::TICK);
                if !follow(&now) {
                    handle.cancel();
                }
                if now.phase == crate::Phase::Finished {
                    return handle.wait();
                }
            }
        }
    }
}

/// Runs a job on the calling thread. `follow` is called after each change
/// the job reports and answers whether to go on.
pub fn run_in_place<J: Job>(
    job: J,
    follow: &mut (dyn FnMut(&Snapshot) -> bool + Send),
) -> Result<J::Output, JobError> {
    let sink = Follower {
        shared: Arc::new(Shared::new(None)),
        follow: Mutex::new(follow),
    };
    if sink.shared.begin() {
        sink.shared.finish(execute(job, &sink));
    }
    let shared = sink.shared.clone();
    Handle { shared }.wait()
}

/// Passes what a job reports on to a function of the caller.
struct Follower<'a, T> {
    shared: Arc<Shared<T>>,
    follow: Mutex<&'a mut (dyn FnMut(&Snapshot) -> bool + Send)>,
}

impl<T: Send> Sink for Follower<'_, T> {
    fn note(&self, note: Note) {
        self.shared.note(note);
        let now = self.shared.snapshot();
        let mut follow = self.follow.lock().unwrap_or_else(PoisonError::into_inner);
        if !(*follow)(&now) {
            self.shared.cancel();
        }
    }

    fn stop(&self) -> &Arc<AtomicBool> {
        self.shared.stop()
    }
}

/// A job given to a [`Runner`]. Dropping it cancels the job: nobody could
/// take its output any more.
pub struct Handle<T> {
    shared: Arc<Shared<T>>,
}

impl<T> Handle<T> {
    /// Where the job stands.
    pub fn snapshot(&self) -> Snapshot {
        self.shared.snapshot()
    }

    pub fn is_finished(&self) -> bool {
        self.shared.finished()
    }

    /// Asks the job to stop. One that does not within a few seconds has its
    /// process ended. The outcome is then Cancelled, whatever the job does.
    /// A job that is over already keeps its outcome.
    pub fn cancel(&self) {
        self.shared.cancel();
    }

    /// The outcome, once, when the job is over.
    pub fn take(&self) -> Option<Result<T, JobError>> {
        self.shared.take()
    }

    /// Waits until the job is over and gives its outcome.
    ///
    /// # Panics
    /// When the outcome was taken before.
    pub fn wait(self) -> Result<T, JobError> {
        self.shared.wait();
        self.take().expect("the outcome was already taken")
    }
}

impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        self.shared.cancel();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    //! The queue: one thread that runs the jobs one after another.

    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Arc, Mutex, PoisonError, Weak};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use super::Launch;
    use crate::elsewhere::Asking;
    use crate::error::{ErrorKind, Fault};
    use crate::execute::{execute, panic_text};
    use crate::process::supervise;
    use crate::shared::Shared;
    use crate::watch::Sink;
    use crate::{Decoder, Encoder, Job};

    /// How long a wait lasts before the flags are looked at again.
    pub const TICK: Duration = Duration::from_millis(50);

    type Task = Box<dyn FnOnce(&Launch, &AtomicBool) + Send>;

    pub struct Queue {
        /// None once the queue closes, or when its thread did not start.
        tasks: Option<Sender<Task>>,
        thread: Option<JoinHandle<()>>,
        /// Ends a worker without waiting for its answer.
        closing: Arc<AtomicBool>,
        /// The stop flags of the jobs that are not over.
        stops: Mutex<Vec<Weak<AtomicBool>>>,
        /// Whether a job can always be ended, so closing can wait for it.
        endable: bool,
    }

    impl Queue {
        pub fn new(launch: Launch) -> Queue {
            let (tasks, todo) = channel::<Task>();
            let closing = Arc::new(AtomicBool::new(false));
            let endable = matches!(launch, Launch::Process(_));
            let close = closing.clone();
            let thread = std::thread::Builder::new()
                .name("job queue".into())
                .spawn(move || {
                    if let Launch::Process(program) = &launch {
                        program.clean();
                    }
                    for task in todo {
                        // The outcome is stored before the waker is called:
                        // a waker that panics must not end the queue.
                        let _ = catch_unwind(AssertUnwindSafe(|| task(&launch, &close)));
                    }
                })
                .ok();
            Queue {
                tasks: thread.is_some().then_some(tasks),
                thread,
                closing,
                stops: Mutex::default(),
                endable,
            }
        }

        pub fn push<J: Job>(&self, job: J, shared: &Arc<Shared<J::Output>>) {
            {
                let mut stops = self.stops.lock().unwrap_or_else(PoisonError::into_inner);
                stops.retain(|s| s.strong_count() > 0);
                stops.push(Arc::downgrade(shared.stop()));
            }
            let mine = shared.clone();
            let task: Task = Box::new(move |launch, closing| {
                // A waker that panics is caught here too.
                let run = || mine.begin().then(|| run_one(job, launch, &*mine, closing));
                let outcome = catch_unwind(AssertUnwindSafe(run))
                    .unwrap_or_else(|p| Some(Err(Fault::new(ErrorKind::Crashed, panic_text(&*p)))));
                if let Some(outcome) = outcome {
                    mine.finish(outcome);
                }
            });
            let sent = self.tasks.as_ref().is_some_and(|t| t.send(task).is_ok());
            if !sent {
                shared.finish(Err(Fault::new(
                    ErrorKind::Start,
                    "the thread that runs the jobs did not start",
                )));
            }
        }
    }

    impl Drop for Queue {
        fn drop(&mut self) {
            self.closing.store(true, Ordering::SeqCst);
            let stops = self.stops.get_mut().unwrap_or_else(PoisonError::into_inner);
            for stop in stops.iter().filter_map(Weak::upgrade) {
                stop.store(true, Ordering::SeqCst);
            }
            self.tasks = None;
            if let Some(thread) = self.thread.take().filter(|_| self.endable) {
                let _ = thread.join();
            }
        }
    }

    fn run_one<J: Job>(
        job: J,
        launch: &Launch,
        sink: &dyn Sink,
        closing: &AtomicBool,
    ) -> Result<J::Output, Fault> {
        if matches!(launch, Launch::InPlace) {
            return execute(job, sink);
        }
        let unfit = |what: &str, e: crate::CodecError| {
            Fault::new(ErrorKind::Protocol, format!("{what} of {}: {e}", J::NAME))
        };
        let mut input = Encoder::new();
        job.encode(&mut input).map_err(|e| unfit("input", e))?;
        drop(job);
        let input = input.finish();
        let output = match launch {
            // Answered above.
            Launch::InPlace => return Err(Fault::new(ErrorKind::Start, "")),
            Launch::Process(program) => supervise(program, J::NAME, input, sink, closing)?,
            Launch::Elsewhere(there) => there
                .run(J::NAME, input, &Asking { sink, closing })
                .map_err(|(kind, why)| Fault::new(kind, why))?,
        };
        let mut from = Decoder::new(&output);
        let result = J::decode_output(&mut from).map_err(|e| unfit("output", e))?;
        from.finish().map_err(|e| unfit("output", e))?;
        Ok(result)
    }
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
