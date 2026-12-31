// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opened documents get what lacks of their geometry from threads beside the
//! window (docs/design/kept-geometry.md, "Opening shows what there is"):
//! each part on its own, shown as it comes. The front end asks for it with
//! [`Workspace::set_computes_beside`], starts what is left with
//! [`Workspace::start_filling`] and takes what is done with
//! [`Workspace::take_filled`], where it runs long operations. Without that
//! (headless, the web, tests) opening computes everything, as before.

use super::Workspace;
use crate::progress::{self, Progress, Status};
use crate::session_filling::{Filled, Work};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

/// Tells the front end that something is done.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// How long [`Workspace::wait_filling`] sleeps between two looks at Cancel.
const LOOK: Duration = Duration::from_millis(50);

/// The filling of the open documents.
#[derive(Default)]
pub(super) struct State {
    /// Documents are shown with what there is, and the rest is computed
    /// beside.
    beside: bool,
    wake: Option<Wake>,
    running: Option<Running>,
    /// Done, not shown yet.
    done: Vec<Filled>,
}

/// Documents computed side by side.
struct Running {
    whole: Arc<Progress>,
    parts: Vec<(String, Arc<Progress>)>,
    made: Receiver<Filled>,
    ended: usize,
    /// The documents ([`crate::session::Session`]'s serial) without a result.
    left: Vec<u64>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.whole.cancel();
    }
}

impl Workspace {
    /// Documents opened from now on are shown with what was kept of them,
    /// and what has to be computed is computed on threads of its own;
    /// `wake` is called when some of it is done.
    pub fn set_computes_beside(&mut self, wake: Option<Wake>) {
        self.filling.beside = wake.is_some() && cfg!(not(target_arch = "wasm32"));
        self.filling.wake = wake;
    }

    pub(super) fn computes_beside(&self) -> bool {
        self.filling.beside
    }

    /// Whether some open document lacks what is computed beside it.
    pub fn fills(&self) -> bool {
        self.docs.iter().any(|e| e.session.waits_for_geometry())
    }

    /// The document the threads are at, where in it, and how many documents
    /// of how many are done.
    pub fn filling_status(&self) -> Option<(Status, usize, usize)> {
        let running = self.filling.running.as_ref()?;
        let all = running.parts.iter().map(|(name, p)| (name, p.status()));
        // The one with the most to do still, of those begun.
        let begun = all.filter(|(_, s)| s.total > 0 && s.index < s.total);
        let (name, mut status) = begun.max_by_key(|(_, s)| s.total - s.index)?;
        status.document.clone_from(name);
        Some((status, running.ended, running.parts.len()))
    }

    /// Starts computing what the open documents lack, if that waits and
    /// nothing runs already.
    pub fn start_filling(&mut self) {
        if self.filling.running.is_some() || !self.filling.beside {
            return;
        }
        let sessions = self.docs.iter_mut().map(|e| &mut e.session);
        let work: Vec<Work> = sessions.filter_map(|s| s.take_work()).collect();
        if !work.is_empty() {
            self.filling.running = Some(start(work, self.filling.wake.clone()));
        }
    }

    /// Cancel: what is not computed yet waits for Update.
    pub fn stop_filling(&mut self) {
        if let Some(running) = &self.filling.running {
            running.whole.cancel();
        }
    }

    /// Whether [`Workspace::take_filled`] has something to show.
    pub fn filled(&mut self) -> bool {
        self.receive(Duration::ZERO);
        !self.filling.done.is_empty()
    }

    /// Takes the next result, waiting up to `wait` for it.
    fn receive(&mut self, wait: Duration) {
        let Some(running) = &mut self.filling.running else {
            return;
        };
        let mut wait = wait;
        loop {
            match running.made.recv_timeout(wait) {
                Ok(filled) => {
                    running.ended += 1;
                    running.left.retain(|s| *s != filled.serial);
                    self.filling.done.push(filled);
                    wait = Duration::ZERO;
                }
                Err(RecvTimeoutError::Timeout) => return,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        // One that failed gives nothing: its features wait for Update.
        let left = std::mem::take(&mut running.left);
        self.filling.running = None;
        for e in &mut self.docs {
            if left.contains(&e.session.serial) {
                e.session.give_up_waiting();
            }
        }
    }

    /// For every document that lacks something: its updates take only what
    /// there is while `on`.
    pub(super) fn hold_waiting(&mut self, on: bool) {
        for e in &mut self.docs {
            e.session.hold_while_waiting(on);
        }
    }

    /// Shows what was computed so far, in the parts and in the products that
    /// have them.
    pub fn take_filled(&mut self) {
        let done = std::mem::take(&mut self.filling.done);
        if done.is_empty() {
            return;
        }
        for filled in done {
            let mut sessions = self.docs.iter_mut().map(|e| &mut e.session);
            // Closed meanwhile, or another document since: not wanted.
            if let Some(s) = sessions.find(|s| s.serial == filled.serial) {
                s.take_filled(filled);
            }
        }
        self.sync_products();
        self.start_filling();
    }

    /// Waits until the open documents (`all`), or the active one, lack
    /// nothing, for a long operation that reads their geometry: up to `most`,
    /// and until its Cancel. It then goes on with what there is.
    pub fn wait_filling(&mut self, all: bool, most: Option<Duration>) {
        let since = crate::diag::Stopwatch::start();
        let operation = progress::current();
        loop {
            self.start_filling();
            let waits = if all || !self.cx.doc.is_part() {
                self.fills()
            } else {
                self.waits_for_geometry()
            };
            let late = most.is_some_and(|m| since.ms() >= m.as_secs_f64() * 1000.0);
            let cancelled = operation.as_ref().is_some_and(|p| p.cancelled());
            if !waits || late || cancelled || self.filling.running.is_none() {
                return;
            }
            if let (Some(p), Some((status, done, total))) = (&operation, self.filling_status()) {
                p.beside("progress_open_parts", Some(&status.document), done, total);
            }
            self.receive(LOOK.min(most.unwrap_or(LOOK)));
            self.take_filled();
        }
    }
}

/// Runs `work` on threads of its own, the longest document first.
#[cfg(not(target_arch = "wasm32"))]
fn start(work: Vec<Work>, wake: Option<Wake>) -> Running {
    use std::sync::Mutex;
    let whole = Arc::new(Progress::new());
    let parts: Vec<(String, Arc<Progress>)> = work
        .iter()
        .map(|w| {
            let own = Progress::part_of(whole.clone());
            (w.name().to_owned(), Arc::new(own))
        })
        .collect();
    let left = work.iter().map(Work::serial).collect();
    let (send, made) = std::sync::mpsc::channel();
    let own: Vec<Arc<Progress>> = parts.iter().map(|p| p.1.clone()).collect();
    let sizes: Vec<usize> = work.iter().map(Work::size).collect();
    let work: Vec<Mutex<Option<Work>>> = work.into_iter().map(|w| Mutex::new(Some(w))).collect();
    let run = move || {
        let mut order: Vec<usize> = (0..work.len()).collect();
        // One sender for each: the channel closes with the last of them.
        let senders: Vec<Mutex<std::sync::mpsc::Sender<Filled>>> =
            order.iter().map(|_| Mutex::new(send.clone())).collect();
        drop(send);
        order.sort_by_key(|&k| std::cmp::Reverse(sizes[k]));
        kangal_kernel::parallel::map_in_order(&order, |k| {
            let Some(work) = work[k].lock().ok().and_then(|mut w| w.take()) else {
                return;
            };
            let _installed = progress::install(own[k].clone());
            let one = std::panic::AssertUnwindSafe(|| work.run());
            let Ok(filled) = std::panic::catch_unwind(one) else {
                log::error!("a document opened could not be computed");
                return;
            };
            if let Ok(send) = senders[k].lock() {
                let _ = send.send(filled);
            }
            if let Some(wake) = &wake {
                wake();
            }
        });
        drop(senders);
        if let Some(wake) = &wake {
            wake();
        }
    };
    let spawned = std::thread::Builder::new()
        .name("filling".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(run);
    if let Err(e) = spawned {
        // The channel is closed: the parts wait for Update.
        log::error!("no thread to compute the documents opened: {e}");
    }
    Running {
        whole,
        parts,
        made,
        ended: 0,
        left,
    }
}

/// The web build has no threads: opening computes there.
#[cfg(target_arch = "wasm32")]
fn start(work: Vec<Work>, _wake: Option<Wake>) -> Running {
    let left = work.iter().map(Work::serial).collect();
    let (send, made) = std::sync::mpsc::channel();
    for w in work {
        let _ = send.send(w.run());
    }
    Running {
        whole: Arc::default(),
        parts: Vec::new(),
        made,
        ended: 0,
        left,
    }
}
