// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of the command journal (docs/design/journal.md): the
//! recording hook the entry points of `session/` call, `Session::journal`
//! and `Session::replay`. The step types and the text form are `journal.rs`.

use crate::command::{Field, FieldValue, FileRequest, Pick, SelItem};
use crate::i18n::tr;
use crate::journal::{
    self, Item, Journal, JournalError, PickRec, Settings, Start, Step, Target, Val,
};
use crate::journal_start::changes_settings;
use crate::journal_trust::Whose;
use crate::naming::SubRef;
use crate::outlets::{keep_near, Outlets};
use crate::selecting::SelectOp;
use crate::session::Session;
use crate::sketch::{Geom, Ref};
use glam::{DVec2, DVec3};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Numbers beyond this are refused by a replay (a hand-edited file): no model
/// is that large, and the geometry code assumes sane values.
const LIMIT: f64 = 1e9;

/// The steps up to the last save are kept while they are at most this many.
const KEPT: usize = 20_000;

#[derive(Default)]
struct State {
    journal: Journal,
    /// Entry points currently running; only the outermost one records, so a
    /// click that calls `offer` that calls `ok` is one step.
    depth: u32,
    /// The settings the steps so far were made with.
    settings: Option<Settings>,
    /// What the last macro said (status bar), and whether it ran to the end.
    message: Option<(String, bool)>,
    /// Index of the first step after the stored snapshot of the document
    /// (docs/design/recovery.md); a drag never folds into a step before it.
    base: usize,
    /// Changes with every recorded or taken-back step: a cheap way to ask
    /// "did the journal change?".
    rev: u64,
}

impl State {
    /// Appends `step`, folding a drag into the drag before it. Returns the
    /// index it now has.
    fn record(&mut self, step: Step) -> usize {
        self.message = None;
        self.rev += 1;
        // A number the text cannot hold (NaN) would make the whole file
        // unreadable: say so in a note instead.
        let step = if serde_json::from_str::<Step>(&step.text()).is_ok() {
            step
        } else {
            Step::Note {
                text: "a step with a number that cannot be written was not recorded".into(),
            }
        };
        let steps = &mut self.journal.steps;
        let fold = match (steps.last().filter(|_| steps.len() > self.base), &step) {
            (Some(Step::Drag { .. }), Step::Drag { .. }) => true,
            (
                Some(Step::DragLabel { constraint: a, .. }),
                Step::DragLabel { constraint: b, .. },
            ) => a == b,
            // A slider moved, or a simulation played: where it ended.
            (Some(Step::Set { key: a, .. }), Step::Set { key: b, .. }) => {
                a == b && PLAYED.contains(&a.as_str())
            }
            _ => false,
        };
        if fold {
            let last = steps.len() - 1;
            steps[last] = step;
            return last;
        }
        steps.push(step);
        steps.len() - 1
    }
}

/// The rows that move by themselves, every frame a step
/// ([`crate::command::Command::play`]): of a mechanism and of a result.
const PLAYED: [&str; 2] = [crate::kinematics::VALUE_ROW, "f_ana_phase"];

/// The journal a session keeps, shared with the guards of the running entry
/// points. A lock, not a `RefCell`, so that a session can go to a worker
/// thread for a long operation (long-operations.md); it is never contended.
pub(crate) struct JournalCell(Arc<RwLock<State>>);

/// Reads `state` (a poisoned lock still holds the journal as it was).
fn read(state: &RwLock<State>) -> RwLockReadGuard<'_, State> {
    state.read().unwrap_or_else(|e| e.into_inner())
}

/// Writes `state`.
fn write(state: &RwLock<State>) -> RwLockWriteGuard<'_, State> {
    state.write().unwrap_or_else(|e| e.into_inner())
}

impl Default for JournalCell {
    fn default() -> Self {
        let mut state = State::default();
        state.journal.steps.push(Step::Note {
            text: "new document".into(),
        });
        state.base = 1;
        JournalCell(Arc::new(RwLock::new(state)))
    }
}

/// Held by an entry point of the session while it runs.
pub(crate) struct Rec {
    state: Arc<RwLock<State>>,
    slot: Option<usize>,
}

impl Rec {
    /// The entry point did nothing worth replaying (a command that was
    /// refused, an OK that failed): the step is taken back.
    pub(crate) fn discard(&self) {
        if let Some(slot) = self.slot {
            let mut st = write(&self.state);
            if st.journal.steps.len() == slot + 1 {
                st.journal.steps.pop();
                st.rev += 1;
            }
        }
    }
}

impl Drop for Rec {
    fn drop(&mut self) {
        let mut st = write(&self.state);
        st.depth = st.depth.saturating_sub(1);
    }
}

/// Commands whose run and dialog are not part of a macro: files, the program's
/// own windows, the camera and the display.
fn run_unrecorded(id: &str) -> bool {
    id.starts_with("view_")
        || id.starts_with(crate::plugin_script::PREFIX)
        || crate::interface::run::is_interface_command(id)
        || matches!(
            id,
            "new"
                | "open"
                | "close"
                | "window_next"
                | "window_previous"
                | "exit"
                | "save"
                | "save_as"
                | "shortcuts"
                | "about"
                | "open_guide"
                | "report_problem"
                | "options"
                | "view_background"
                | "ana_computers"
                | "journal_save"
                | "journal_run"
                | "save_bug_report"
                | "drawing_print"
                | "view_picture"
                | "picture_size"
                | "drawing_export_pdf"
                | "drw_export_pdf"
                | "drawing_export_dxf"
                | "drawing_export_svg"
                | "export"
                | "export_drawings"
                | "open_parts"
                | "asm_new_version"
                | "fit_all"
                | "normal_view"
                | "center_graph"
                | "reframe_on"
                | "zoom_area"
                | "select_other"
                | "select_preselection"
                | "update_diagnosis"
                | "parents_children"
                | "feature_net"
                | "feature_times"
        )
}

/// Can a macro or a plugin run command `id`? Only one that was opened to them
/// ([`crate::registry::Cmd::in_macros`]).
pub fn runs_in_macro(id: &str) -> bool {
    let aliases = crate::workbench::aliases();
    let id = aliases.iter().find(|a| a.0 == id).map_or(id, |a| a.1);
    crate::workbench::command_info(id).is_some_and(|c| c.in_macros)
}

/// Does a journal stop at command `id`? At those a recording never holds,
/// but for the camera: files, the options, the program's own windows.
pub(crate) fn closed_to_journals(id: &str) -> bool {
    let camera = id.starts_with("view_") && id != "view_picture"
        || matches!(
            id,
            "fit_all" | "normal_view" | "center_graph" | "reframe_on"
        );
    run_unrecorded(id) && !camera
}

/// What a replay did.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplayResult {
    /// Steps in the journal.
    pub total: usize,
    /// Steps carried out before it stopped (all of them when it did not).
    pub done: usize,
    pub failure: Option<ReplayFailure>,
    /// Steps that asked for files: a replay asks for no place to save and
    /// reads none, so that was left out.
    pub exports: usize,
}

/// The step the session refused.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplayFailure {
    /// 1-based.
    pub step: usize,
    /// The step as written in the journal.
    pub text: String,
    /// Why, in the session language.
    pub reason: String,
}

impl ReplayResult {
    pub fn is_ok(&self) -> bool {
        self.failure.is_none()
    }

    /// One line for the status bar.
    pub fn text(&self, lang: crate::i18n::Lang) -> String {
        match &self.failure {
            None => {
                let mut text = tr(lang, "journal_done").replace("{}", &self.total.to_string());
                if self.exports > 0 {
                    let left = tr(lang, "journal_no_exports");
                    text.push_str(&left.replace("{}", &self.exports.to_string()));
                }
                text
            }
            Some(f) => tr(lang, "journal_stopped")
                .replace("{}", &f.step.to_string())
                .replace("{s}", &f.text)
                .replace("{r}", &f.reason),
        }
    }
}

fn pick_rec(pick: Pick) -> PickRec {
    match pick {
        Pick::Feature(feature) => PickRec::Feature { feature },
        Pick::Sub(feature, sub) => {
            let (kind, index) = match sub {
                SubRef::Face(i) => ("face", i),
                SubRef::Edge(i) => ("edge", i),
                SubRef::Vertex(i) => ("vertex", i),
            };
            PickRec::Sub {
                feature,
                kind: kind.into(),
                index,
            }
        }
        Pick::Sketch(at) => PickRec::Sketch { at },
        Pick::Face(face) | Pick::FaceOn(_, face) => PickRec::Face { face },
        Pick::Element(sketch, element) => PickRec::Element { sketch, element },
        Pick::Several(count) => PickRec::Several { count },
        Pick::Point(p) => PickRec::Point { v: p.to_array() },
        Pick::Frame(frame) => PickRec::Frame { frame },
    }
}

fn pick_of(rec: &PickRec) -> Result<Pick, &'static str> {
    Ok(match rec {
        PickRec::Feature { feature } => Pick::Feature(*feature),
        PickRec::Sub {
            feature,
            kind,
            index,
        } => Pick::Sub(
            *feature,
            match kind.as_str() {
                "face" => SubRef::Face(*index),
                "edge" => SubRef::Edge(*index),
                "vertex" => SubRef::Vertex(*index),
                _ => return Err("journal_why_value"),
            },
        ),
        PickRec::Sketch { at } => Pick::Sketch(*at),
        PickRec::Face { face } => Pick::Face(*face),
        PickRec::Element { sketch, element } => Pick::Element(*sketch, *element),
        PickRec::Several { count } => Pick::Several(*count),
        PickRec::Point { v } => Pick::Point(DVec3::from_array(*v)),
        PickRec::Frame { frame } => Pick::Frame(*frame),
    })
}

/// The value of a row as a step writes it; `None` for rows that are only read.
fn val_of(value: &FieldValue) -> Option<Val> {
    Some(match *value {
        FieldValue::Length(v) => Val::Length { v },
        FieldValue::Angle(v) => Val::Angle { v },
        FieldValue::Bool(v) => Val::Bool { v },
        FieldValue::Number(v) | FieldValue::Slider { value: v, .. } => Val::Number { v },
        FieldValue::Integer { value, .. } => Val::Integer { v: value },
        FieldValue::Choice { selected, options } => Val::Choice {
            selected,
            option: options.get(selected).map(|o| (*o).to_owned()),
        },
        FieldValue::List { selected, .. } | FieldValue::Table { selected, .. } => {
            Val::List { selected }
        }
        FieldValue::Slot { filled, active } => Val::Slot {
            filled: filled.map(pick_rec),
            active,
        },
        FieldValue::Button { .. } => Val::Button,
        FieldValue::Colour { rgb, default, .. } => Val::Colour {
            v: (!default).then(|| crate::options::hex(rgb)),
        },
        FieldValue::Info(_)
        | FieldValue::Count(_)
        | FieldValue::Reading { .. }
        | FieldValue::ReadingPoint { .. }
        | FieldValue::Text
        | FieldValue::Chart
        | FieldValue::Edit
        | FieldValue::Heading => return None,
    })
}

fn item_of(item: &SelItem) -> Item {
    match item {
        SelItem::Feature(feature) => Item::Feature { feature: *feature },
        SelItem::Sub { feature, name } => Item::Sub {
            feature: *feature,
            name: name.clone(),
        },
        SelItem::Element { sketch, id } => Item::Element {
            sketch: *sketch,
            element: *id,
        },
        SelItem::Point { sketch, at } => Item::Point {
            sketch: *sketch,
            at: *at,
        },
        SelItem::Constraint { sketch, id } => Item::Constraint {
            sketch: *sketch,
            constraint: *id,
        },
        SelItem::Frame(frame) => Item::Frame { frame: *frame },
    }
}

fn finite(values: &[f64]) -> Result<(), &'static str> {
    if values.iter().all(|v| v.is_finite() && v.abs() <= LIMIT) {
        Ok(())
    } else {
        Err("journal_why_number")
    }
}

impl Session {
    // ---- recording ----------------------------------------------------------------

    /// Called first by every entry point that changes the session. `step`
    /// builds the step (only asked when this is the outermost entry point; it
    /// may decline). Keep the result alive until the entry point ends.
    pub(crate) fn rec(&self, step: impl FnOnce(&Session) -> Option<Step>) -> Rec {
        let outer = read(&self.journal.0).depth == 0;
        let step = if outer { step(self) } else { None };
        // What is picked for a plugin is not the user's step: the journal has
        // what the plugin then does.
        let step = step.filter(|s| !(s.is_pick() && self.in_plugin_dialog()));
        let changed = step.as_ref().and_then(|s| self.settings_step(s));
        let new = step.is_some() && read(&self.journal.0).journal.start.is_none();
        let start = new.then(|| Start::of(self));
        let mut st = write(&self.journal.0);
        st.depth += 1;
        if let Some(start) = start {
            st.settings = Some(start.settings.clone());
            st.journal.start = Some(start);
        } else if let Some((settings, told)) = changed {
            st.settings = Some(settings.clone());
            if told {
                st.record(Step::Settings { settings });
            }
        }
        let slot = step.map(|s| st.record(s));
        Rec {
            state: self.journal.0.clone(),
            slot,
        }
    }

    /// The settings as they are now when they differ from what the journal
    /// knows, and whether it needs a step that says so: not when the last
    /// step changed them itself. Looked at when a command starts.
    fn settings_step(&self, step: &Step) -> Option<(Settings, bool)> {
        if !matches!(step, Step::Run { .. } | Step::Activate { .. }) {
            return None;
        }
        let now = Settings::of(self);
        let st = read(&self.journal.0);
        let known = st.settings.as_ref()?;
        let told = !st.journal.steps.last().is_some_and(changes_settings);
        (*known != now).then_some((now, told))
    }

    /// Is the dialog of a plugin's command open?
    fn in_plugin_dialog(&self) -> bool {
        self.active_id()
            .is_some_and(|id| id.starts_with(crate::plugin_script::PREFIX))
    }

    /// A tool whose dialog is not part of a macro (Options) is running.
    pub(crate) fn journal_quiet(&self) -> bool {
        self.active_id().is_some_and(run_unrecorded)
    }

    /// The step for `run` / `run_sticky` of `id`.
    pub(crate) fn run_step(id: &str, sticky: bool) -> Option<Step> {
        (!run_unrecorded(id)).then(|| Step::Run {
            command: id.to_owned(),
            sticky,
        })
    }

    /// The step for a row changed by the user; `None` for rows that are only read.
    pub(crate) fn set_step(&self, key: &str, value: &FieldValue) -> Option<Step> {
        if self.active_id().is_none() || self.journal_quiet() {
            return None;
        }
        Some(Step::Set {
            key: key.to_owned(),
            value: val_of(value)?,
        })
    }

    /// The step for text typed into an editable row.
    /// A number comes here with a point already (`Session::typed_number`): a
    /// macro does the same on every computer, whatever sign was typed.
    pub(crate) fn set_text_step(&self, key: &str, text: &str) -> Option<Step> {
        if self.active_id().is_none() || self.journal_quiet() {
            return None;
        }
        Some(Step::Set {
            key: key.to_owned(),
            value: Val::Text { v: text.to_owned() },
        })
    }

    pub(crate) fn live_step(
        &self,
        key: &str,
        value: &Option<FieldValue>,
        hold: bool,
    ) -> Option<Step> {
        self.active_id()?;
        let value = match value {
            Some(v) => Some(val_of(v)?),
            None => None,
        };
        Some(Step::Live {
            key: key.to_owned(),
            value,
            hold,
        })
    }

    pub(crate) fn items_step(items: &[SelItem], op: SelectOp) -> Step {
        Step::SelectTrapped {
            items: items.iter().map(item_of).collect(),
            additive: op == SelectOp::Add,
            op: matches!(op, SelectOp::Remove | SelectOp::Toggle).then_some(op),
        }
    }

    pub(crate) fn drag_step(targets: &[crate::constrain::Drag]) -> Step {
        Step::Drag {
            targets: targets
                .iter()
                .map(|t| Target {
                    point: t.point,
                    x: t.to.x,
                    y: t.to.y,
                })
                .collect(),
        }
    }

    pub(crate) fn sub_step(
        &self,
        feature: crate::doc::FeatureId,
        sub: SubRef,
        additive: bool,
        at: Option<DVec3>,
    ) -> Option<Step> {
        let shape = self.cx.build.shape(feature).filter(|s| !s.is_mesh())?;
        let name = shape.name_of(sub);
        Some(Step::ClickSub {
            feature,
            name,
            additive,
            at: at.map(|p| p.to_array()),
        })
    }

    /// A new document: the journal starts again with `note`.
    pub(crate) fn journal_restart(&mut self, note: String) {
        self.undo_group = None;
        self.group_from = None;
        let mut st = write(&self.journal.0);
        st.journal = Journal {
            start: None,
            steps: vec![Step::Note { text: note }],
        };
        st.settings = None;
        st.message = None;
        st.base = 1;
        st.rev += 1;
    }

    // ---- recovery (docs/design/recovery.md) ------------------------------------------

    /// The document was stored: the steps so far are part of the stored
    /// snapshot, the recovery record starts again from here.
    pub(crate) fn journal_rebase(&mut self) {
        let recording = self.interface.recording.is_some();
        let mut st = write(&self.journal.0);
        // A session of days: what is saved need not be told from its start.
        // A macro being recorded counts from a place in it.
        let n = st.journal.steps.len();
        if n > KEPT && !recording && self.undo_group.is_none() {
            let text = format!("the {n} steps before this save were not kept");
            st.journal = Journal {
                start: None,
                steps: vec![Step::Note { text }],
            };
            st.settings = None;
        }
        st.base = st.journal.steps.len();
        st.rev += 1;
    }

    /// Changes whenever the journal does.
    pub(crate) fn journal_rev(&self) -> u64 {
        read(&self.journal.0).rev
    }

    /// How many steps there are since the stored snapshot.
    #[doc(hidden)]
    pub fn recovery_step_count(&self) -> usize {
        let st = read(&self.journal.0);
        st.journal.steps.len().saturating_sub(st.base)
    }

    /// The steps since the stored snapshot from number `from` (0-based, as
    /// counted by [`Session::recovery_step_count`]) up to `to`.
    pub(crate) fn recovery_steps(&self, from: usize, to: usize) -> Vec<Step> {
        let st = read(&self.journal.0);
        let end = (st.base + to).min(st.journal.steps.len());
        let start = (st.base + from).min(end);
        st.journal.steps[start..end].to_vec()
    }

    // ---- reading --------------------------------------------------------------------

    /// Everything the session did since it started or since the document was
    /// last created or opened.
    pub fn journal(&self) -> Journal {
        read(&self.journal.0).journal.clone()
    }

    /// What the last macro said, and whether it ran to the end. Shown in the
    /// status bar until the next action.
    pub fn macro_message(&self) -> Option<(String, bool)> {
        read(&self.journal.0).message.clone()
    }

    /// Puts a message of the front end in the status bar's place for macro
    /// results (recovery says what it recovered there); `ok` false shows it as
    /// a problem.
    pub fn set_status_message(&mut self, text: String, ok: bool) {
        write(&self.journal.0).message = Some((text, ok));
    }

    /// The Save Journal command: the journal as a file for the front end to store.
    pub(crate) fn journal_save_request(&mut self) {
        let text = self.journal().text();
        self.cx.file_request = Some(FileRequest::Export {
            name: self.cx.doc.state.name.clone(),
            extension: journal::EXTENSION,
            bytes: text.into_bytes(),
        });
    }

    // ---- replay ---------------------------------------------------------------------

    /// Reads a journal text the user recorded and replays it; the result is
    /// also kept for the status bar (`macro_message`). A text that is not a
    /// journal is an error and does nothing. For one that others may have
    /// written: `Workspace::run_journal_of_others`.
    pub fn run_macro(&mut self, text: &str) -> Result<ReplayResult, JournalError> {
        self.run_journal(text, Whose::Own)
    }

    pub(crate) fn run_journal(
        &mut self,
        text: &str,
        whose: Whose,
    ) -> Result<ReplayResult, JournalError> {
        let journal = Journal::parse(text).inspect_err(|e| {
            let message = e.text(self.lang);
            write(&self.journal.0).message = Some((message, false));
        })?;
        let grouped = self.in_group();
        let result = self.replay_of(&journal, whose);
        if !grouped {
            // It stopped, or its text ended, in the middle of a group.
            self.group_end();
        }
        Ok(result)
    }

    /// Carries the steps of `journal` out through the session's own entry
    /// points, so they are recorded in the live journal like any action. Stops
    /// at the first step the session refuses; the steps before it stay applied.
    ///
    /// No step reaches a file: what one asked for (to save, to open, a vault,
    /// a script) is dropped after it and counted, commands about files are
    /// refused, and links lead only into the document's own folder. Nor does
    /// the user's material library change. The steps are the user's own.
    pub fn replay(&mut self, journal: &Journal) -> ReplayResult {
        self.replay_of(journal, Whose::Own)
    }

    /// [`Self::replay`] of what the user did before a crash: the links are
    /// the user's own. Requests are dropped too, for they were answered.
    pub(crate) fn replay_own(&mut self, journal: &Journal) -> ReplayResult {
        self.replay_of(journal, Whose::Recovered)
    }

    pub(crate) fn replay_of(&mut self, journal: &Journal, whose: Whose) -> ReplayResult {
        let waiting = Outlets::take(&mut self.cx);
        let library = self.cx.library.clone();
        let total = journal.steps.len();
        let mut result = ReplayResult {
            total,
            done: 0,
            failure: None,
            exports: 0,
        };
        let ids = journal.start.as_ref().and_then(|s| s.ids_in(self));
        let mut own = self.borrow_settings(journal);
        for (i, step) in journal.steps.iter().enumerate() {
            let here = match &ids {
                Some(ids) => ids.step(step),
                None => Ok(step.clone()),
            };
            let outcome = match here {
                Ok(step) => self.apply_of(step, whose),
                Err(name) => Err(self.why("journal_why_named").replace("{}", &name)),
            };
            if matches!(step, Step::Settings { .. }) {
                own.1 = Settings::of(self);
            }
            if Outlets::take(&mut self.cx).reached_out() {
                result.exports += 1;
            }
            if let Err(reason) = outcome {
                result.failure = Some(ReplayFailure {
                    step: i + 1,
                    text: step.text(),
                    reason,
                });
                break;
            }
            result.done = i + 1;
        }
        self.give_settings_back(own);
        waiting.give_back(&mut self.cx);
        if self.cx.library.changed != library.changed || self.cx.library != library {
            self.cx.library = library;
        }
        let ok = result.is_ok();
        write(&self.journal.0).message = Some((result.text(self.lang), ok));
        result
    }

    /// The settings `journal` was recorded with, for its replay: the user's
    /// own are returned, with those it runs under.
    pub(crate) fn borrow_settings(&mut self, journal: &Journal) -> (Settings, Settings) {
        let own = Settings::of(self);
        if let Some(start) = &journal.start {
            start.settings.lend(self);
        }
        (own, Settings::of(self))
    }

    /// The user's settings are back after a replay, unless its steps changed
    /// them (a macro that turns the grid on).
    pub(crate) fn give_settings_back(&mut self, (own, lent): (Settings, Settings)) {
        if own != lent && Settings::of(self) == lent {
            own.lend(self);
        }
    }

    /// [`Self::apply_kept`] as far as steps of `whose` go.
    fn apply_of(&mut self, mut step: Step, whose: Whose) -> Result<(), String> {
        self.may_replay(&step, whose)?;
        let _others = (whose == Whose::Others).then(crate::acting::script);
        if whose != Whose::Recovered {
            keep_near(&mut step);
        }
        let before = self.active_id();
        self.apply_kept(&step)?;
        match whose {
            Whose::Others => self.close_the_closed(&step, before),
            Whose::Own | Whose::Recovered => Ok(()),
        }
    }

    /// [`Session::apply`]; a panic in it leaves the document as it was
    /// before the step, with nothing running, so that work can go on.
    fn apply_kept(&mut self, step: &Step) -> Result<(), String> {
        use std::panic::{catch_unwind, AssertUnwindSafe};
        let depth = self.cx.doc.undo_depth();
        let Ok(done) = catch_unwind(AssertUnwindSafe(|| self.apply(step))) else {
            // What the step held is thrown away, not asked to end.
            self.active = None;
            self.cx.committed = None;
            self.cx.follow_up = None;
            self.cx.doc.roll_back_to(depth);
            self.cx.selection.clear();
            let edited = self.cx.active_sketch;
            if edited.is_some_and(|id| self.cx.doc.feature(id).is_none()) {
                self.cx.active_sketch = None;
            }
            let again = catch_unwind(AssertUnwindSafe(|| self.refresh()));
            if again.is_err() {
                log::error!(target: "kangal_core::journal", "the update after a failed step failed too");
            }
            self.group_follows();
            return Err(self.why("journal_why_internal"));
        };
        self.group_follows();
        done
    }

    fn why(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn feature_exists(&self, id: crate::doc::FeatureId) -> Result<(), String> {
        if self.cx.doc.feature(id).is_some()
            || self.product_item_exists(id)
            || self.drawing_item_exists(id)
        {
            Ok(())
        } else {
            Err(self
                .why("journal_why_object")
                .replace("{}", &id.0.to_string()))
        }
    }

    fn element_exists(
        &self,
        sketch: crate::doc::FeatureId,
        id: crate::sketch::ElementId,
    ) -> Result<(), String> {
        self.feature_exists(sketch)?;
        if self
            .cx
            .doc
            .sketch(sketch)
            .and_then(|s| s.element(id))
            .is_some()
        {
            Ok(())
        } else {
            Err(self
                .why("journal_why_element")
                .replace("{}", &id.0.to_string()))
        }
    }

    fn ref_exists(&self, sketch: crate::doc::FeatureId, at: Ref) -> Result<(), String> {
        match at.geom {
            Geom::Element(id) => self.element_exists(sketch, id),
            _ => Ok(()),
        }
    }

    fn constraint_exists(&self, id: crate::sketch::ConstraintId) -> Result<(), String> {
        let found = self
            .cx
            .active_sketch
            .and_then(|s| self.cx.doc.sketch(s))
            .is_some_and(|s| s.constraint(id).is_some());
        if found {
            Ok(())
        } else {
            Err(self
                .why("journal_why_constraint")
                .replace("{}", &id.0.to_string()))
        }
    }

    /// Row `key` of the open dialog or tool settings as it is now.
    #[doc(hidden)]
    pub fn field_now(&self, key: &str) -> Option<FieldValue> {
        self.dialog()
            .and_then(|rows: Vec<Field>| rows.into_iter().find(|f| f.key == key))
            .map(|f| f.value)
            .or_else(|| {
                self.tool_settings()
                    .and_then(|t| t.field(key).map(|f| f.value))
            })
    }

    /// The row value a step stands for, shaped like the row as it is now.
    fn value_of(&self, key: &str, val: &Val) -> Result<FieldValue, String> {
        let bad = || self.why("journal_why_value");
        Ok(match val {
            Val::Length { v } => {
                finite(&[*v]).map_err(|k| self.why(k))?;
                FieldValue::Length(*v)
            }
            Val::Angle { v } => {
                finite(&[*v]).map_err(|k| self.why(k))?;
                FieldValue::Angle(*v)
            }
            Val::Number { v } => {
                finite(&[*v]).map_err(|k| self.why(k))?;
                match self.field_now(key) {
                    Some(FieldValue::Slider { min, max, unit, .. }) => FieldValue::Slider {
                        value: *v,
                        min,
                        max,
                        unit,
                    },
                    _ => FieldValue::Number(*v),
                }
            }
            Val::Bool { v } => FieldValue::Bool(*v),
            Val::Button => FieldValue::Button { enabled: true },
            Val::Text { .. } | Val::Formula { .. } => return Err(bad()),
            Val::Colour { v } => match self.field_now(key) {
                Some(FieldValue::Colour {
                    rgb,
                    mixed,
                    can_default,
                    ..
                }) => match v {
                    Some(text) => FieldValue::Colour {
                        rgb: crate::options::parse_hex(text).ok_or_else(bad)?,
                        default: false,
                        mixed,
                        can_default,
                    },
                    None if can_default => FieldValue::Colour {
                        rgb,
                        default: true,
                        mixed,
                        can_default,
                    },
                    None => return Err(bad()),
                },
                _ => return Err(bad()),
            },
            Val::Slot { filled, active } => FieldValue::Slot {
                filled: match filled {
                    Some(p) => Some(pick_of(p).map_err(|k| self.why(k))?),
                    None => None,
                },
                active: *active,
            },
            Val::Integer { v } => match self.field_now(key) {
                Some(FieldValue::Integer { min, max, .. }) => FieldValue::Integer {
                    value: *v,
                    min,
                    max,
                },
                _ => return Err(bad()),
            },
            Val::Choice { selected, option } => match self.field_now(key) {
                Some(FieldValue::Choice { options, .. }) => {
                    let named = option
                        .as_ref()
                        .and_then(|name| options.iter().position(|o| o == name));
                    let selected = named.unwrap_or(*selected);
                    if selected >= options.len() {
                        return Err(bad());
                    }
                    FieldValue::Choice { options, selected }
                }
                _ => return Err(bad()),
            },
            Val::List { selected } => match self.field_now(key) {
                Some(FieldValue::List { rows, .. }) => FieldValue::List {
                    rows,
                    selected: *selected,
                },
                Some(FieldValue::Table { rows, .. }) => FieldValue::Table {
                    rows,
                    selected: *selected,
                },
                _ => return Err(bad()),
            },
        })
    }

    fn need_command(&self) -> Result<(), String> {
        if self.active_id().is_some() {
            Ok(())
        } else {
            Err(self.why("journal_why_no_command"))
        }
    }

    fn need_sketch(&self) -> Result<crate::doc::FeatureId, String> {
        self.cx
            .active_sketch
            .ok_or_else(|| self.why("journal_why_no_sketch"))
    }

    /// Carries out one step; `Err` is the reason it was refused.
    fn apply(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::Note { .. } => {}
            Step::Settings { settings } => settings.lend(self),
            Step::Run { command, sticky } => {
                let ran = if *sticky {
                    self.run_sticky(command)
                } else {
                    self.run(command)
                };
                if !ran {
                    return Err(crate::tool_search::unavailable_reason(self, command)
                        .unwrap_or_else(|| self.why("journal_why_run")));
                }
            }
            Step::Click {
                feature,
                additive,
                at,
            } => {
                self.feature_exists(*feature)?;
                match at {
                    Some(p) => {
                        finite(p)?;
                        self.click_at(*feature, DVec3::from_array(*p), *additive)
                    }
                    None => self.click(*feature, *additive),
                }
            }
            Step::ClickSub {
                feature,
                name,
                additive,
                at,
            } => {
                self.feature_exists(*feature)?;
                let sub = match self.cx.build.shape(*feature) {
                    Some(shape) => shape.resolve(name).map_err(|key| self.why(key))?,
                    None => return Err(self.why("journal_why_no_solid")),
                };
                match at {
                    Some(p) => {
                        finite(p)?;
                        self.click_sub_at(*feature, sub, DVec3::from_array(*p), *additive)
                    }
                    None => self.click_sub(*feature, sub, *additive),
                }
            }
            Step::ClickElement {
                sketch,
                element,
                additive,
            } => {
                self.element_exists(*sketch, *element)?;
                self.click_sketch_element(*sketch, *element, *additive);
            }
            Step::ClickHandle { index } => self.click_handle(*index),
            Step::DragHandle { index, by } => self.drag_handle(*index, DVec3::from_array(*by)),
            Step::ClickFrame { frame, additive } => {
                if let Some(system) = frame.system {
                    self.feature_exists(system)?;
                }
                self.click_frame(*frame, *additive);
            }
            Step::ClickPoint { at, additive } => {
                let sketch = self.need_sketch()?;
                self.ref_exists(sketch, *at)?;
                self.click_point(*at, *additive);
            }
            Step::ClickConstraint {
                constraint,
                additive,
            } => {
                self.constraint_exists(*constraint)?;
                self.try_click_constraint(*constraint, *additive)
                    .map_err(|r| r.text(self.lang))?;
            }
            Step::EditConstraint { constraint } => {
                self.constraint_exists(*constraint)?;
                self.try_edit_constraint(*constraint)
                    .map_err(|r| r.text(self.lang))?;
            }
            Step::EditPoint { at } => {
                let sketch = self.need_sketch()?;
                self.ref_exists(sketch, *at)?;
                self.try_edit_point(*at).map_err(|r| r.text(self.lang))?;
            }
            Step::SelectTrapped {
                items,
                additive,
                op,
            } => {
                let mut out = Vec::new();
                for item in items {
                    out.push(self.sel_item(item)?);
                }
                match op {
                    Some(op) => self.select_items(out, *op),
                    None => self.select_trapped(out, *additive),
                }
            }
            Step::ClickEmpty => self.click_empty(),
            Step::Activate { feature } => {
                self.feature_exists(*feature)?;
                self.activate_alone(*feature);
            }
            Step::Point { x, y, tol } => {
                finite(&[*x, *y, *tol])?;
                self.need_sketch()?;
                if !self.request().point {
                    return Err(self.why("journal_why_no_point"));
                }
                self.point(DVec2::new(*x, *y), *tol);
            }
            Step::HoldSnap { to } => self.set_forced_snap(*to),
            Step::CommandDragStart { x, y, tol } => {
                finite(&[*x, *y, *tol])?;
                self.try_command_drag_start(DVec2::new(*x, *y), *tol)
                    .map_err(|r| r.text(self.lang))?;
            }
            Step::CommandDragEnd { x, y, tol } => {
                finite(&[*x, *y, *tol])?;
                self.need_command()?;
                self.command_drag_end(DVec2::new(*x, *y), *tol);
            }
            Step::DoubleClick => self.double_click(),
            Step::Set { key, value } => {
                self.need_command()?;
                let cell = crate::command::cell_name(key).is_some();
                if !cell && self.field_now(key).is_none() {
                    return Err(self.why("journal_why_field").replace("{}", key));
                }
                if let Val::Text { v } = value {
                    self.set_field_text(key, v);
                    return self.step_error();
                }
                if let Val::Formula { text } = value {
                    return self
                        .set_field_formula(key, text)
                        .map_err(|e| e.text(self.lang));
                }
                let value = self.value_of(key, value)?;
                self.set_field(key, value);
            }
            Step::Live { key, value, hold } => {
                self.need_command()?;
                let value = match value {
                    Some(v) => Some(self.value_of(key, v)?),
                    None => None,
                };
                self.live(key, value, *hold);
                self.step_error()?;
            }
            Step::Press { key } => {
                self.need_command()?;
                self.press(key);
                self.step_error()?;
            }
            Step::Ok => {
                self.need_command()?;
                self.ok();
                self.step_error()?;
            }
            Step::Cancel => self.cancel(),
            Step::SwitchMode { command } => {
                if !self.switch_mode(command) {
                    return Err(self.why("journal_why_mode"));
                }
            }
            Step::CycleMode => {
                if !self.cycle_mode() {
                    return Err(self.why("journal_why_mode"));
                }
            }
            Step::DragStart => {
                if !self.drag_start() {
                    return Err(self.why("journal_why_drag"));
                }
            }
            Step::Drag { targets } => {
                let mut out = Vec::new();
                let sketch = self.need_sketch()?;
                for t in targets {
                    finite(&[t.x, t.y])?;
                    self.ref_exists(sketch, t.point)?;
                    out.push(crate::constrain::Drag {
                        point: t.point,
                        to: DVec2::new(t.x, t.y),
                    });
                }
                self.drag(&out);
            }
            Step::DragEnd => self.drag_end(),
            step @ (Step::AddParameter { .. }
            | Step::SetParameter { .. }
            | Step::SetParameters { .. }
            | Step::RemoveFormula { .. }
            | Step::RenameParameter { .. }
            | Step::DeleteParameter { .. }) => self.apply_param_step(step)?,
            Step::Isolate { feature } => {
                self.feature_exists(*feature)?;
                if !self.isolate_feature(*feature) {
                    return Err(self.why("journal_why_internal"));
                }
            }
            Step::Product { edit } => self.apply_product_step(edit).map_err(|k| self.why(k))?,
            Step::Artisan { feature, edit } => {
                self.feature_exists(*feature)?;
                self.artisan_edit(*feature, edit)?;
            }
            Step::KeepMacro { name, text } => self
                .keep_macro(name, text.as_deref())
                .map_err(|k| self.why(k))?,
            Step::GroupStart => self.group_start(),
            Step::GroupEnd => self.group_end(),
            Step::RememberResult { result } => {
                self.remember_result(result.clone());
            }
            Step::ChangeResult { change } => self.change_result(change)?,
            Step::KeepComputation { computation } => {
                self.keep_computation((**computation).clone())?;
            }
            Step::ForgetComputation { id } => self.forget_computation(*id)?,
            Step::AddShape { name, shape } => {
                self.add_shape(name, shape)?;
            }
            Step::Graph { edit } => {
                self.graph_edit(edit)?;
            }
            Step::Diagram { study, edit } => {
                self.edit_diagram_of(*study, edit)?;
            }
            Step::SheetPoint { x, y } => {
                finite(&[*x, *y])?;
                if !self.drawing_point(DVec2::new(*x, *y)) {
                    return Err(self.why("refuse_no_sheet_point"));
                }
            }
            Step::SheetMove { feature, by } => {
                finite(by.as_flattened())?;
                let legs: Vec<DVec2> = by.iter().map(|leg| DVec2::from_array(*leg)).collect();
                self.drawing_move(*feature, &legs)
                    .map_err(|r| r.text(self.lang))?;
            }
            Step::DragLabel { constraint, x, y } => {
                finite(&[*x, *y])?;
                self.constraint_exists(*constraint)?;
                self.drag_label(*constraint, DVec2::new(*x, *y));
            }
        }
        Ok(())
    }

    /// A command that refused an OK or a button says so in `error`.
    fn step_error(&self) -> Result<(), String> {
        match self.error {
            Some(key) => Err(self.why(key)),
            None => Ok(()),
        }
    }

    fn sel_item(&self, item: &Item) -> Result<SelItem, String> {
        Ok(match item {
            Item::Feature { feature } => {
                self.feature_exists(*feature)?;
                SelItem::Feature(*feature)
            }
            Item::Sub { feature, name } => {
                self.feature_exists(*feature)?;
                SelItem::Sub {
                    feature: *feature,
                    name: name.clone(),
                }
            }
            Item::Element { sketch, element } => {
                self.element_exists(*sketch, *element)?;
                SelItem::Element {
                    sketch: *sketch,
                    id: *element,
                }
            }
            Item::Point { sketch, at } => {
                self.feature_exists(*sketch)?;
                self.ref_exists(*sketch, *at)?;
                SelItem::Point {
                    sketch: *sketch,
                    at: *at,
                }
            }
            Item::Constraint { sketch, constraint } => {
                self.feature_exists(*sketch)?;
                SelItem::Constraint {
                    sketch: *sketch,
                    id: *constraint,
                }
            }
            Item::Frame { frame } => {
                if let Some(system) = frame.system {
                    self.feature_exists(system)?;
                }
                SelItem::Frame(*frame)
            }
        })
    }
}

#[cfg(test)]
#[path = "session_journal_tests.rs"]
mod tests;
