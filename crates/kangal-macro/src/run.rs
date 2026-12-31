// SPDX-License-Identifier: AGPL-3.0-or-later
//! The run of a macro: one undo step, stopped at the first step that is
//! refused. It goes on in slices, so that a front end stays alive, can show
//! each line and can ask for values in between.

use crate::again::Again;
use crate::host::{Bridge, Known};
use crate::json::from_json;
use crate::outside::{Answer, Outside, Poll};
use crate::questions::{before_the_run, Question};
use crate::text::{compile, compile_with};
use kangal_core::computation::{Computation, Computed, Shown};
use kangal_core::computed_shown::value_text;
use kangal_core::doc::FeatureId;
use kangal_core::journal::Settings;
use kangal_core::plugin_result::PluginResult;
use kangal_core::plugin_script::{Keeps, May, ScriptCall};
use kangal_core::session::Session;
use kangal_core::workspace::Workspace;
use kangal_script::{Limits, Machine, Program, ScriptError, State, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Where a run stands after a slice.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Running,
    /// Line by line: before this line.
    Paused(u32),
    /// It asks for a value ([`Run::open_questions`]).
    Asking,
    Done,
    /// Stopped: where and why. What it did before stays, as one undo step.
    Failed(ScriptError),
}

pub struct Run {
    name: String,
    machine: Machine,
    known: Known,
    questions: Vec<Question>,
    /// The document it began in.
    document: u64,
    begun: bool,
    ended: bool,
    /// What a run that fails did is taken back (a plugin).
    takes_back: bool,
    /// What the part remembers of a plugin that made something.
    result: Option<PluginResult>,
    /// What becomes of what it computed.
    keeps: Option<Keeps>,
    /// A result is made again: in a copy of the part (`again.rs`).
    again: Option<Box<Again>>,
    /// The generator whose answer the run waits for (`outside`).
    generator: Option<Generator>,
    /// Its answer waits while a dialog or a sketch is open.
    polite: bool,
}

/// How far a generator is.
enum Generator {
    /// To be started.
    Asked(Box<ScriptCall>),
    Works(Box<Outside>),
    /// Its answer waits for its place.
    Gave(Box<Answer>),
}

impl Run {
    /// Prepares the run of `text`, a macro called `name`; nothing is done
    /// yet. The error is a mistake in the text.
    pub fn new(ws: &Workspace, name: &str, text: &str) -> Result<Run, ScriptError> {
        Ok(Run::of_program(ws, name, compile(text)?))
    }

    fn of_program(ws: &Workspace, name: &str, program: Program) -> Run {
        let questions = before_the_run(&program);
        Run {
            name: name.to_owned(),
            machine: Machine::new(Arc::new(program), Limits::default()),
            known: Known {
                first: ws.cx.doc.state.next_id,
                made: BTreeMap::new(),
                answers: BTreeMap::new(),
                open: None,
                settings: None,
                values: BTreeMap::new(),
                tables: BTreeMap::new(),
                shown: None,
                file: None,
                given: Vec::new(),
                picked: BTreeMap::new(),
                may: May {
                    change: true,
                    save: true,
                    run: false,
                },
            },
            takes_back: false,
            result: None,
            keeps: None,
            again: None,
            generator: None,
            polite: false,
            questions,
            document: ws.serial(),
            begun: false,
            ended: false,
        }
    }

    /// Prepares the run a plugin's dialog left. When it fails, the document
    /// is as it was before.
    pub fn of_plugin(ws: &Workspace, call: &ScriptCall) -> Result<Run, ScriptError> {
        let again = call
            .again
            .map(|at| Again::new(ws, at, call.replace))
            .transpose();
        let again = again.map_err(at_the_start)?;
        let there = again.as_ref().map_or(ws, |a| &a.copy);
        let shared = call.shared.iter().map(|(n, t)| (n.as_str(), t.as_str()));
        let shared: Vec<(&str, &str)> = shared.collect();
        let text = match call.keeps {
            // Nothing is computed to take one out.
            Some(Keeps::Forget(_)) => "",
            _ => call.text.as_str(),
        };
        let program = compile_with(text, &shared)?;
        let mut run = Run::of_program(there, &call.name, program);
        run.again = again.map(Box::new);
        run.result = Some(call.result.clone()).filter(|r| !r.plugin.is_empty());
        run.keeps = call.keeps.clone();
        run.known.shown = Some(Shown::default());
        for (key, value) in &call.values {
            let value = from_json("", value).map_err(at_the_start)?;
            run.known.values.insert(key.clone(), value);
        }
        run.known.tables = call.tables.clone();
        // What computes and makes no feature cannot make one by mistake.
        run.known.may = May {
            change: call.may.change && !call.computes,
            ..call.may
        };
        if call.program.is_some() {
            if !call.may.run {
                return Err(at_the_start("it may not start its program".into()));
            }
            let picked = call.values.iter().map(|(k, v)| (k.clone(), features(v)));
            run.known.picked = picked.collect();
            run.generator = Some(Generator::Asked(Box::new(call.clone())));
        }
        run.takes_back = true;
        Ok(run)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// What it asks for and has no answer to: before the run all questions
    /// that stand in the text, later the one it waits at.
    pub fn open_questions(&self) -> Vec<Question> {
        if let Some(q) = &self.known.open {
            return vec![q.clone()];
        }
        let answers = &self.known.answers;
        let open = self.questions.iter();
        open.filter(|q| !answers.contains_key(&q.text))
            .cloned()
            .collect()
    }

    /// Answers a question by its text.
    pub fn answer(&mut self, question: &str, value: Value) {
        self.known.open.take_if(|q| q.text == question);
        self.known.answers.insert(question.to_owned(), value);
    }

    /// Answers everything that is open with its first value.
    pub fn answer_with_first_values(&mut self) {
        for q in self.open_questions() {
            self.answer(&q.text, q.value);
        }
    }

    /// Pauses before every line, or no longer.
    pub fn set_by_line(&mut self, on: bool) {
        self.machine.set_by_line(on);
    }

    /// The line it is at.
    pub fn line(&self) -> u32 {
        self.machine.line()
    }

    /// What it printed, with the lines.
    pub fn printed(&self) -> &[(u32, String)] {
        self.machine.printed()
    }

    /// The numbers, tables and charts a plugin showed.
    pub fn shown(&self) -> Option<&Shown> {
        self.known.shown.as_ref()
    }

    /// The numbers a plugin showed, a line each, in the units of the user.
    fn results(&self, ws: &Workspace) -> Vec<String> {
        let f = ws.cx.options.reading_format();
        let all = self.shown().map_or(&[][..], |s| &s.results);
        let line = |r: &Computed| format!("{}: {}", r.head.name, value_text(r, &f));
        all.iter().map(line).collect()
    }

    /// What the generator says of itself while the run waits for it.
    pub fn waits_for(&self) -> Option<Waits> {
        match self.generator.as_ref()? {
            Generator::Asked(_) => Some(Waits::Works(String::new())),
            Generator::Works(o) => Some(Waits::Works(o.says())),
            Generator::Gave(_) => Some(Waits::Place),
        }
    }

    /// The answer of a generator waits until no dialog and no sketch is
    /// open: a person goes on working meanwhile.
    pub fn be_polite(&mut self) {
        self.polite = true;
    }

    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Goes on for about `slice` steps of work.
    pub fn advance(&mut self, ws: &mut Workspace, slice: u64) -> Progress {
        if !self.ended {
            match self.wait(ws) {
                Ok(true) => return Progress::Running,
                Ok(false) => {}
                Err(why) => {
                    // Nothing was begun in the part, whatever is open there.
                    self.machine.stop(&why);
                    self.ended = true;
                    let progress = Progress::Failed(outside(why));
                    self.say(ws, &progress);
                    return progress;
                }
            }
        }
        let Some(mut again) = self.again.take() else {
            return self.go_on(ws, slice);
        };
        let ended = self.ended;
        if !ended && !again.still_fits(ws) {
            self.machine
                .stop("the part was changed, so the run stopped");
        }
        let mut progress = self.go_on(&mut again.copy, slice);
        if !ended && self.ended {
            if progress == Progress::Done {
                if let Err(why) = again.take_over(ws) {
                    progress = Progress::Failed(at_the_start(why));
                }
            }
            self.say(ws, &progress);
        }
        self.again = Some(again);
        progress
    }

    /// Goes on with the generator; false when there is none, or no more.
    fn wait(&mut self, ws: &Workspace) -> Result<bool, String> {
        let Some(generator) = self.generator.take() else {
            return Ok(false);
        };
        // Another document may be open while it works, but not none.
        let own = self.again.as_ref().map_or(self.document, |a| a.document());
        let of = |id| ws.document(id).map(Session::serial) == Some(own);
        if !ws.documents().iter().any(|d| of(d.id)) {
            return Err("its document was closed".into());
        }
        if kangal_core::kernel::interrupt::stopped() {
            return Err("stopped".into());
        }
        let next = match generator {
            Generator::Asked(call) => {
                let there = self.again.as_ref().map_or(ws, |a| &a.copy);
                let started = Outside::start(there, &call);
                Generator::Works(Box::new(started?))
            }
            Generator::Works(mut outside) => match outside.poll() {
                Poll::Waiting => {
                    outside.tell(&self.name);
                    Generator::Works(outside)
                }
                Poll::Done(answer) => Generator::Gave(Box::new(answer)),
                Poll::Failed(why) => return Err(why),
            },
            Generator::Gave(answer) => {
                let busy = ws.active_id().is_some() || ws.cx.active_sketch.is_some();
                if ws.serial() != own || self.polite && busy {
                    Generator::Gave(answer)
                } else {
                    let program = compile(&answer.steps());
                    let program = program.map_err(|e| format!("its steps cannot be read: {e}"))?;
                    self.machine = Machine::new(Arc::new(program), Limits::default());
                    self.known.given = answer.shapes;
                    return Ok(false);
                }
            }
        };
        self.generator = Some(next);
        Ok(true)
    }

    /// [`Self::advance`] in the workspace the script works in.
    fn go_on(&mut self, ws: &mut Workspace, slice: u64) -> Progress {
        if !self.begun {
            self.begun = true;
            // A dialog left open would take the first steps as its own.
            if ws.active_id().is_some() {
                ws.cancel();
            }
            ws.group_start();
            // What a plugin's dialog was given is in its values.
            if self.takes_back && !ws.cx.selection.is_empty() {
                ws.click_empty();
            }
        }
        if !self.ended && ws.serial() != self.document {
            self.machine
                .stop("another document was made active, so the run stopped");
        }
        let known = &mut self.known;
        match self.machine.run(&mut Bridge { ws, known }, slice) {
            State::Running => Progress::Running,
            State::Paused(line) => Progress::Paused(line),
            State::Waiting => Progress::Asking,
            State::Done(_) => self.end(ws, None),
            State::Failed(e) => self.end(ws, Some(&e)),
        }
    }

    /// The user stops it; what it did stays, as one undo step.
    pub fn stop(&mut self, ws: &mut Workspace) {
        self.machine.stop("stopped");
        // A generator is told, and nothing was begun in the part.
        if self.generator.take().is_some() {
            let stopped = format!("{}: stopped", self.name);
            ws.set_status_message(stopped, false);
        }
        // What was done of a result in its copy stays there.
        if self.begun {
            self.advance(ws, 1);
        }
        self.ended = true;
    }

    /// Closes the undo step and says in the status bar how it went.
    fn end(&mut self, ws: &mut Workspace, failure: Option<&ScriptError>) -> Progress {
        if std::mem::replace(&mut self.ended, true) {
            return failure.map_or(Progress::Done, |e| Progress::Failed(e.clone()));
        }
        // Why what was computed could not be kept.
        let mut unkept = None;
        let of = |id: &kangal_core::workspace::DocumentId| {
            ws.document(*id).map(Session::serial) == Some(self.document)
        };
        let id = ws.documents().iter().map(|d| d.id).find(of);
        if let Some(session) = id.and_then(|id| ws.document_mut(id)) {
            // The half-filled dialog of a run that stopped belongs to it.
            if failure.is_some() && session.active_id().is_some() {
                session.cancel();
            }
            let depth = session.undo_group_start();
            let result = self.result.take().filter(|_| failure.is_none());
            match (self.keeps.take(), result) {
                (Some(keeps), Some(result)) => {
                    let shown = self.known.shown.clone().unwrap_or_default();
                    unkept = keep(session, keeps, result, shown).err();
                }
                (None, Some(result)) => {
                    session.remember_result(result);
                }
                (_, None) => {}
            }
            session.group_end();
            if failure.is_some() && self.takes_back {
                if depth.is_some_and(|d| session.cx.doc.undo_depth() > d) {
                    session.run("undo");
                }
            }
            if failure.is_none() && self.known.file.is_some() {
                session.cx.file_request = self.known.file.take();
            }
            // The user's settings are back, unless a step switched one.
            if let Some((own, lent)) = self.known.settings.take() {
                if Settings::of(session) == lent {
                    own.lend(session);
                }
            }
        }
        let failure = failure.cloned().or(unkept.map(outside));
        let progress = failure.map_or(Progress::Done, Progress::Failed);
        self.say(ws, &progress);
        progress
    }

    /// How it went, in the status bar.
    fn say(&self, ws: &mut Workspace, progress: &Progress) {
        let text = match progress {
            Progress::Failed(e) if e.line == 0 => format!("{}: {}", self.name, e.message),
            Progress::Failed(e) => format!("{}: stopped at {e}", self.name),
            // Of a plugin the first line of its report: its script is not
            // open beside it.
            _ => {
                let printed = self.printed().first().filter(|_| self.takes_back);
                let printed = printed.map(|(_, text)| text.clone());
                match printed.or_else(|| self.results(ws).into_iter().next()) {
                    Some(text) => {
                        let text: String = text.chars().take(STATUS).collect();
                        format!("{}: {text}", self.name)
                    }
                    None => format!("{}: done", self.name),
                }
            }
        };
        ws.set_status_message(text, *progress == Progress::Done);
    }
}

/// Does with what was computed as the dialog said.
fn keep(session: &mut Session, keeps: Keeps, of: PluginResult, shown: Shown) -> Result<(), String> {
    match keeps {
        Keeps::Forget(id) => session.forget_computation(id),
        Keeps::Put {
            id,
            name,
            as_parameters,
        } => {
            let computation = Computation {
                id,
                name,
                of,
                as_parameters,
                shown,
                ..Computation::default()
            };
            session.keep_computation(computation).map(|_| ())
        }
    }
}

/// What a run waits for.
#[derive(Clone, Debug, PartialEq)]
pub enum Waits {
    /// The generator works, and says this.
    Works(String),
    /// Its answer is here, but a dialog or a sketch is open, or another
    /// document.
    Place,
}

/// The features a value of a dialog is of.
fn features(value: &serde_json::Value) -> Vec<FeatureId> {
    let one = |v: &serde_json::Value| Some(FeatureId(v.get("feature")?.as_u64()?));
    match value.as_array() {
        Some(list) => list.iter().filter_map(one).collect(),
        None => one(value).into_iter().collect(),
    }
}

/// So many characters of a report stand in the status bar.
const STATUS: usize = 200;

/// What is wrong with a run before its first line, or after its last.
fn at_the_start(message: String) -> ScriptError {
    ScriptError {
        line: 1,
        column: 1,
        message,
    }
}

/// What a generator says, which has no lines.
fn outside(message: String) -> ScriptError {
    ScriptError {
        line: 0,
        column: 0,
        message,
    }
}

/// Runs what the dialog of a plugin left to its end; the answer says how it
/// went, with what it printed.
pub fn run_plugin(ws: &mut Workspace, call: &ScriptCall) -> String {
    let name = &call.name;
    let mut run = match Run::of_plugin(ws, call) {
        Ok(run) => run,
        Err(e) => return format!("{name}: {e}"),
    };
    let mut out = loop {
        match run.advance(ws, u64::MAX) {
            Progress::Done => break format!("{name}: done"),
            Progress::Failed(e) if e.line == 0 => {
                break format!("{name}: {}; the document is as it was before", e.message)
            }
            Progress::Failed(e) => {
                break format!("{name}: stopped at {e}; the document is as it was before")
            }
            Progress::Asking => run.answer_with_first_values(),
            Progress::Running | Progress::Paused(_) => {}
        }
    };
    for (_, text) in run.printed() {
        out += &format!("\n{text}");
    }
    for text in run.results(ws) {
        out += &format!("\n{text}");
    }
    out
}

/// Runs a macro that asks for nothing to its end: whether it got there.
/// `None`, and nothing done, when it has questions.
pub fn run_to_end(ws: &mut Workspace, name: &str, text: &str) -> Option<bool> {
    let mut run = match Run::new(ws, name, text) {
        Ok(run) => run,
        Err(e) => {
            ws.set_status_message(format!("{name}: {e}"), false);
            return Some(false);
        }
    };
    if !run.open_questions().is_empty() {
        return None;
    }
    loop {
        match run.advance(ws, u64::MAX) {
            Progress::Done => return Some(true),
            Progress::Failed(_) => return Some(false),
            // A question that is put together while running: its first
            // value, since nobody is there to answer.
            Progress::Asking => run.answer_with_first_values(),
            Progress::Running | Progress::Paused(_) => {}
        }
    }
}
