// SPDX-License-Identifier: AGPL-3.0-or-later
//! The run list (docs/design/run-list.md): computations that go on beside the
//! work, in the order of a list the user can change, several at once within a
//! limit of memory. The list knows nothing of what is computed: that is a
//! [`Work`], which the crate of a workbench gives. All open documents share one
//! list; commands reach it through `Cx::runs`, and the workspace carries it on
//! (`workspace_runs.rs`).

pub mod past;

use crate::command::Cx;
use crate::i18n::{tr, Lang};
use crate::options::Options;
use crate::platform::now_ms;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("run_waits", "waits", ""),
    ("run_held", "held back", ""),
    ("run_waits_for", "waits: {}", ""),
    (
        "run_alone",
        "waits to be computed alone, with all the memory",
        "",
    ),
    ("run_goes", "is being computed", ""),
    (
        "run_dialog",
        "computed, comes in when the open window is closed",
        "",
    ),
    ("run_done", "computed", ""),
    ("run_failed", "failed: {}", ""),
    ("run_stopped", "stopped", ""),
    (
        "run_too_long",
        "stopped after {} min, the longest one may take",
        "",
    ),
    ("run_time_of", "{} of about {}", ""),
    ("run_no_document", "its document was closed", ""),
    ("run_is_there", "on {}: {}", ""),
    ("run_was_there", "computed on {}", ""),
    ("run_not_there", "{} (not elsewhere: {})", ""),
    ("runs_note", "{} of {} computed: {}", ""),
    (
        "runs_note_hover",
        "The run list computes beside your work. Analysis > Run List shows it.",
        "",
    ),
];

/// What a computation may take.
pub struct Share {
    /// The user's, with the threads and the memory it may take.
    pub options: Options,
    /// It has all there is.
    pub is_whole: bool,
    /// The other computer it is to be computed on, by its name.
    pub on: Option<String>,
}

/// May a waiting computation begin?
#[derive(Clone, Debug, PartialEq)]
pub enum Ready {
    Now,
    /// Not before others of the list; what it waits for, in words.
    Waits(String),
    /// There is nothing left to do.
    Done,
    /// It cannot, and why.
    Never(String),
}

/// How a computation that is over ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Ended {
    /// What it gave is in the document.
    Done,
    Failed(String),
    /// Its share was too small: once more, with all there is.
    Alone,
    /// Once more, for a reason of its own.
    Again,
    /// The other computer did not do it, and why: once more, on this one.
    Here(String),
}

/// One computation of the list.
pub trait Work: Send {
    /// What it computes, an id in its document.
    fn subject(&self) -> u64;

    /// `open`: what else of the same document waits or runs.
    fn ready(&self, cx: &Cx, open: &[u64]) -> Ready;

    /// Takes the state its document has now, and begins. An error is in words.
    fn begin(&mut self, cx: &Cx, share: &Share) -> Result<(), String>;

    /// Where it stands, in words; `None`: it is over.
    fn look(&mut self) -> Option<String>;

    /// Can another computer do it?
    fn can_leave(&self) -> bool {
        false
    }

    /// The number of the process it is computed in, when it has one.
    fn process(&self) -> Option<u32> {
        None
    }

    /// Something else is computed at the same time: how long it takes says
    /// nothing.
    fn not_alone(&mut self) {}

    /// Asks it to end; what it has done is thrown away.
    fn stop(&mut self);

    /// It is over: puts what it gave into the document.
    fn finish(&mut self, cx: &mut Cx) -> Ended;

    /// Nothing else of its document waits or runs any more, and something of
    /// it was computed: what is made once at the end is made here.
    fn all_done(&self, _cx: &mut Cx) {}
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Waiting,
    Running,
    Done,
    Failed(String),
    Stopped,
}

impl State {
    /// Does it still wait or run?
    pub fn is_open(&self) -> bool {
        matches!(self, State::Waiting | State::Running)
    }
}

/// A row of the list.
pub struct Run {
    pub id: u64,
    /// The permanent id of its document, and its name.
    pub document: String,
    pub of: String,
    pub name: String,
    pub state: State,
    /// It is passed over until it is let go.
    pub held: bool,
    /// It needs all the memory.
    pub alone: bool,
    /// The other computer it goes to or was computed on, by its name.
    pub on: Option<String>,
    /// Why another computer did not do it.
    pub came_back: Option<String>,
    /// Where it stands, or what it waits for.
    pub note: String,
    pub(crate) work: Box<dyn Work>,
    /// It is over and waits for its document to take what it gave.
    pub(crate) is_over: bool,
    /// When it began, ms of the clock.
    pub began: Option<f64>,
    seconds: Option<f64>,
    /// How long it was foretold to take, s.
    pub told: Option<f64>,
}

impl Run {
    pub fn subject(&self) -> u64 {
        self.work.subject()
    }

    /// The number of the process it is computed in now.
    pub fn process(&self) -> Option<u32> {
        self.work.process()
    }

    /// How long it has been computed, in s.
    pub fn seconds(&self) -> Option<f64> {
        let since = |from: f64| now_ms().map(|now| (now - from).max(0.0) / 1000.0);
        self.seconds.or_else(|| since(self.began?))
    }

    /// How long it has been computed, and what it was foretold to take.
    pub fn time(&self, lang: Lang) -> String {
        let Some(now) = self.seconds().map(time_text) else {
            return String::new();
        };
        match self.told.filter(|_| self.state == State::Running) {
            Some(told) => tr(lang, "run_time_of").replacen("{}", &now, 1).replacen(
                "{}",
                &past::about(told),
                1,
            ),
            None => now,
        }
    }

    /// Its state in words.
    pub fn text(&self, lang: Lang) -> String {
        let own = self.state_text(lang);
        let of_two =
            |key: &str, a: &str, b: &str| tr(lang, key).replacen("{}", a, 1).replacen("{}", b, 1);
        match (&self.on, &self.came_back) {
            (Some(on), _) if self.state == State::Done => {
                tr(lang, "run_was_there").replacen("{}", on, 1)
            }
            (Some(on), _) if self.state.is_open() => of_two("run_is_there", on, &own),
            (None, Some(why)) => of_two("run_not_there", &own, why),
            _ => own,
        }
    }

    fn state_text(&self, lang: Lang) -> String {
        let with = |key: &str, what: &str| tr(lang, key).replacen("{}", what, 1);
        match &self.state {
            State::Waiting if self.held => tr(lang, "run_held").into(),
            State::Waiting if self.alone => tr(lang, "run_alone").into(),
            State::Waiting if self.note.is_empty() => tr(lang, "run_waits").into(),
            State::Waiting => with("run_waits_for", &self.note),
            State::Running if self.is_over => tr(lang, "run_dialog").into(),
            State::Running if self.note.is_empty() => tr(lang, "run_goes").into(),
            State::Running => self.note.clone(),
            State::Done => tr(lang, "run_done").into(),
            State::Failed(why) => with("run_failed", why),
            State::Stopped => tr(lang, "run_stopped").into(),
        }
    }

    pub(crate) fn begins(&mut self) {
        self.state = State::Running;
        self.note.clear();
        self.is_over = false;
        self.began = now_ms();
        self.seconds = None;
    }

    pub(crate) fn ends(&mut self, state: State) {
        self.seconds = self.seconds();
        self.began = None;
        self.is_over = false;
        self.note.clear();
        self.state = state;
    }
}

/// The settings of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Computations at the same time.
    pub at_once: usize,
    /// GB for the equations of all of them; `None`: what the options allow
    /// for one.
    pub memory: Option<usize>,
    /// One that takes longer is stopped, min; `None`: none is.
    pub longest: Option<usize>,
    /// The next one begins although one failed.
    pub goes_on: bool,
    /// The window of the list closes when all are done.
    pub closes: bool,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            at_once: 2,
            memory: None,
            longest: None,
            goes_on: true,
            closes: false,
        }
    }
}

/// The most computations at the same time.
pub const MOST_AT_ONCE: usize = 16;

#[derive(Default)]
pub struct List {
    pub runs: Vec<Run>,
    pub rules: Rules,
    /// Nothing new begins.
    pub held: bool,
    /// What was computed on this computer, to foretell the next by.
    pub past: past::History,
    made: u64,
}

impl List {
    /// Puts `work` of document `cx` at the end, unless the same waits or runs
    /// already. One that ended gives way to it.
    pub fn add(&mut self, cx: &Cx, name: String, work: Box<dyn Work>) {
        let document = &cx.doc.meta.id;
        let same = |r: &Run| r.document == *document && r.subject() == work.subject();
        if self.runs.iter().any(|r| same(r) && r.state.is_open()) {
            return;
        }
        self.runs.retain(|r| !same(r));
        self.made += 1;
        self.runs.push(Run {
            id: self.made,
            document: document.clone(),
            of: cx.doc.state.name.clone(),
            name,
            state: State::Waiting,
            held: false,
            alone: false,
            on: None,
            came_back: None,
            note: String::new(),
            work,
            is_over: false,
            began: None,
            seconds: None,
            told: None,
        });
    }

    /// `subject` of `document` was foretold to take `seconds`.
    pub fn foretell(&mut self, document: &str, subject: u64, seconds: f64) {
        let same = |r: &&mut Run| r.document == document && r.subject() == subject;
        if let Some(run) = self.runs.iter_mut().find(same) {
            run.told = Some(seconds);
        }
    }

    /// Something is computed outside the list. Does one of the list run beside
    /// it, so that neither time says anything?
    pub fn shares(&mut self) -> bool {
        let mut any = false;
        for run in &mut self.runs {
            if run.state == State::Running {
                run.work.not_alone();
                any = true;
            }
        }
        any
    }

    /// Row `at` goes to the computer named `on`, or stays here; one that runs
    /// goes on where it is. False: it cannot leave this computer.
    pub fn send_to(&mut self, at: usize, on: Option<String>) -> bool {
        let Some(run) = self.runs.get_mut(at) else {
            return true;
        };
        if run.state == State::Running {
            return true;
        }
        let can = on.is_none() || run.work.can_leave();
        if can {
            run.on = on;
            run.came_back = None;
        }
        can
    }

    /// Moves row `at` one up or down.
    pub fn shift(&mut self, at: usize, up: bool) -> Option<usize> {
        let to = match up {
            true => at.checked_sub(1)?,
            false => at + 1,
        };
        (at.max(to) < self.runs.len()).then(|| {
            self.runs.swap(at, to);
            to
        })
    }

    /// Stops row `at`; what ran before is kept.
    pub fn stop(&mut self, at: usize) {
        let Some(run) = self.runs.get_mut(at).filter(|r| r.state.is_open()) else {
            return;
        };
        if run.state == State::Running {
            run.work.stop();
        }
        run.ends(State::Stopped);
    }

    /// Lets a row that ended, or was stopped, wait again.
    pub fn again(&mut self, at: usize) {
        if let Some(run) = self.runs.get_mut(at).filter(|r| !r.state.is_open()) {
            run.ends(State::Waiting);
            run.alone = false;
        }
    }

    /// Takes row `at` out, stopping it first.
    pub fn remove(&mut self, at: usize) {
        self.stop(at);
        if at < self.runs.len() {
            self.runs.remove(at);
        }
    }

    pub fn running(&self) -> usize {
        let runs = |r: &&Run| r.state == State::Running;
        self.runs.iter().filter(runs).count()
    }

    /// Is there anything that runs or will by itself?
    pub fn goes(&self) -> bool {
        let waits = |r: &Run| r.state == State::Waiting && !r.held && !self.held;
        self.runs
            .iter()
            .any(|r| r.state == State::Running || waits(r))
    }
}

/// The list all open documents share.
#[derive(Clone, Default)]
pub struct Runs(Arc<Mutex<List>>);

impl Runs {
    pub fn list(&self) -> MutexGuard<'_, List> {
        // Plain data: whole also after a panic of its holder.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where `subject` of `document` stands, while it waits or runs.
    pub fn text_of(&self, document: &str, subject: u64, lang: Lang) -> Option<String> {
        let list = self.list();
        let of = |r: &&Run| r.document == document && r.subject() == subject;
        let run = list.runs.iter().find(of).filter(|r| r.state.is_open())?;
        let time = run.time(lang);
        Some(match run.state == State::Running && !time.is_empty() {
            true => format!("{}, {time}", run.text(lang)),
            false => run.text(lang),
        })
    }

    /// For the status bar: how many of how many are done, and what runs.
    pub fn status(&self, lang: Lang) -> Option<String> {
        let list = self.list();
        if !list.goes() {
            return None;
        }
        let done = list.runs.iter().filter(|r| !r.state.is_open()).count();
        let now = list.runs.iter().filter(|r| r.state == State::Running);
        let now: Vec<&str> = now.map(|r| r.name.as_str()).collect();
        Some(
            tr(lang, "runs_note")
                .replacen("{}", &done.to_string(), 1)
                .replacen("{}", &list.runs.len().to_string(), 1)
                .replacen("{}", &now.join(", "), 1),
        )
    }
}

/// A time as `12 s`, `3 min 05 s` or `2 h 07 min`.
pub fn time_text(seconds: f64) -> String {
    match seconds as u64 {
        s @ 0..=59 => format!("{s} s"),
        s @ 60..=3599 => format!("{} min {:02} s", s / 60, s % 60),
        s => format!("{} h {:02} min", s / 3600, s % 3600 / 60),
    }
}
