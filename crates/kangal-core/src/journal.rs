// SPDX-License-Identifier: AGPL-3.0-or-later
//! The command journal (docs/design/journal.md): the steps that changed the
//! session, their text form and how it is read back. Pure data; recording and
//! replay are `session_journal.rs`.
//!
//! A journal file is JSON lines: a header `{"openkangal_journal":1}` (with
//! `start`, what it was recorded on), then one step per line. Numbers are written as the shortest text that reads back as
//! the same `f64`, so a replay is exact.

use crate::doc::FeatureId;
pub use crate::journal_start::{Settings, Start};
use crate::naming::{FaceName, SubName};
use crate::sketch::{ConstraintId, ElementId, Ref};
use serde::{Deserialize, Serialize};

/// The file form this program writes and the newest one it reads.
pub const VERSION: u32 = 1;

/// The key of the header line.
const HEADER_KEY: &str = crate::name::key::JOURNAL;

/// File extension of a saved journal.
pub const EXTENSION: &str = crate::name::ending::JOURNAL;

fn is_false(b: &bool) -> bool {
    !*b
}

/// An object of a selection trap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "item", rename_all = "snake_case")]
pub enum Item {
    Feature {
        feature: FeatureId,
    },
    Sub {
        feature: FeatureId,
        name: SubName,
    },
    Element {
        sketch: FeatureId,
        element: ElementId,
    },
    Point {
        sketch: FeatureId,
        at: Ref,
    },
    Constraint {
        sketch: FeatureId,
        constraint: ConstraintId,
    },
    /// A part of an axis system or an arrow of the part origin.
    Frame {
        frame: crate::reference::FrameRef,
    },
}

/// What a selection box of a dialog holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "pick", rename_all = "snake_case")]
pub enum PickRec {
    Feature {
        feature: FeatureId,
    },
    /// `kind` is `face`, `edge` or `vertex`.
    Sub {
        feature: FeatureId,
        kind: String,
        index: usize,
    },
    Sketch {
        at: Ref,
    },
    Face {
        face: FaceName,
    },
    Element {
        sketch: FeatureId,
        element: ElementId,
    },
    Several {
        count: usize,
    },
    Point {
        v: [f64; 3],
    },
    Frame {
        frame: crate::reference::FrameRef,
    },
}

/// The value of a row of a dialog or a value field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Val {
    /// mm
    Length {
        v: f64,
    },
    /// radians, as the session holds it
    Angle {
        v: f64,
    },
    Bool {
        v: bool,
    },
    Number {
        v: f64,
    },
    Integer {
        v: i64,
    },
    Choice {
        selected: usize,
        /// The key of the option: it is found by this when a later version
        /// has them in another order.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        option: Option<String>,
    },
    List {
        selected: Option<usize>,
    },
    Slot {
        filled: Option<PickRec>,
        active: bool,
    },
    Button,
    /// The text of an editable row (a name).
    Text {
        v: String,
    },
    /// A colour row: `#RRGGBB`, or none for the inherited colour.
    Colour {
        v: Option<String>,
    },
    /// A formula typed into a value row, with parameter names; empty removes
    /// the row's formula.
    Formula {
        text: String,
    },
}

/// A sketch point pulled to a place by a drag.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub point: Ref,
    pub x: f64,
    pub y: f64,
}

/// What one of several parameters got ([`Step::SetParameters`]): a plain
/// value (mm, radians) or a formula.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParameterValue {
    pub target: crate::params::ParamRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// The words of a text or a choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// One semantic action on the session: the vocabulary of the session's own
/// entry points (and of the MCP tools). Objects are named by their ids, which
/// a replay on the same starting document reproduces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    /// Something the journal cannot replay (or the start of a journal): kept
    /// for people, skipped by a replay.
    Note {
        text: String,
    },
    /// The user had changed settings that decide what the next steps do; a
    /// replay has them until it ends.
    Settings {
        settings: Settings,
    },
    /// Start a command (`sticky`: a double-click on its button).
    Run {
        command: String,
        #[serde(default, skip_serializing_if = "is_false")]
        sticky: bool,
    },
    /// Pick an object in the tree or the 3D view, `at` the model point under
    /// the cursor when the command wanted it.
    Click {
        feature: FeatureId,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f64; 3]>,
    },
    /// Pick a face, edge or vertex by its topological name.
    ClickSub {
        feature: FeatureId,
        name: SubName,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f64; 3]>,
    },
    /// Pick an element of a sketch.
    ClickElement {
        sketch: FeatureId,
        element: ElementId,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
    },
    /// Pick a point of an element of the sketch being edited.
    ClickPoint {
        at: Ref,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
    },
    /// Pick a part of an axis system, or an arrow of the part origin, in
    /// the tree or the 3D view.
    ClickFrame {
        frame: crate::reference::FrameRef,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
    },
    /// Click a point the running command offers in the view (a pattern's
    /// instance), by its index in the command's overlay handles.
    ClickHandle {
        index: usize,
    },
    /// Drag a point the running command offers in the view (a control
    /// point of Control Points) by a vector in mm.
    DragHandle {
        index: usize,
        by: [f64; 3],
    },
    ClickConstraint {
        constraint: ConstraintId,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
    },
    EditConstraint {
        constraint: ConstraintId,
    },
    /// Double-click a point element of the sketch being edited: opens its
    /// definition (H, V).
    EditPoint {
        at: Ref,
    },
    SelectTrapped {
        items: Vec<Item>,
        #[serde(default, skip_serializing_if = "is_false")]
        additive: bool,
        /// They leave the selection, or change over, instead (format of the
        /// journal unchanged: absent for the two older meanings).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op: Option<crate::selecting::SelectOp>,
    },
    ClickEmpty,
    /// Double-click an object: edit it.
    Activate {
        feature: FeatureId,
    },
    /// A point on the sketch plane (sketch coordinates, mm) with the snapping
    /// distance.
    Point {
        x: f64,
        y: f64,
        tol: f64,
    },
    /// What the point of the next step is held to (Ctrl, or the contextual
    /// menu of a drawing tool).
    HoldSnap {
        to: crate::session::forced_snap::Forced,
    },
    CommandDragStart {
        x: f64,
        y: f64,
        tol: f64,
    },
    CommandDragEnd {
        x: f64,
        y: f64,
        tol: f64,
    },
    DoubleClick,
    /// A row of the open dialog or tool settings changed.
    Set {
        key: String,
        value: Val,
    },
    /// A value typed into a live field of a sketch tool (`None`: emptied).
    Live {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Val>,
        /// Typed and passed on with Tab: locked, the point not placed yet.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    Press {
        key: String,
    },
    Ok,
    Cancel,
    SwitchMode {
        command: String,
    },
    CycleMode,
    /// A drag of sketch geometry: begin, the last place it was pulled to
    /// (earlier moves are folded into it), end.
    DragStart,
    Drag {
        targets: Vec<Target>,
    },
    DragEnd,
    /// A dimension's value was dragged to (x, y) in sketch coordinates.
    DragLabel {
        constraint: ConstraintId,
        x: f64,
        y: f64,
    },
    /// A click on the sheet of a drawing for the running command, sheet mm.
    SheetPoint {
        x: f64,
        y: f64,
    },
    /// A view, a dimension, a note or a table was dragged on its sheet: by
    /// how much (sheet mm), in legs where a dimension turned on the way.
    SheetMove {
        feature: FeatureId,
        by: Vec<[f64; 2]>,
    },
    /// A user parameter was added (parameters.md): its kind, its name (the
    /// default one when absent), its value (mm, radians) or formula.
    AddParameter {
        kind: crate::params::ParamKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        value: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        formula: Option<String>,
        /// The words of a text or a choice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// The list of a choice.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        choices: Vec<String>,
    },
    /// A parameter got a plain value (mm, radians) or a formula (names as
    /// typed).
    SetParameter {
        target: crate::params::ParamRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        formula: Option<String>,
        /// The words of a text or a choice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// Several parameters got a value or a formula at once.
    SetParameters {
        values: Vec<ParameterValue>,
    },
    /// The formula of a parameter was removed (its value stays).
    RemoveFormula {
        target: crate::params::ParamRef,
    },
    /// A user parameter or a relation was renamed.
    RenameParameter {
        id: crate::params::ParamId,
        name: String,
    },
    /// A user parameter (with the formulas that use it) or a relation was
    /// deleted.
    DeleteParameter {
        id: crate::params::ParamId,
        /// What became of what read it; not said: deleted with it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        readers: Option<crate::params::readers::Readers>,
    },
    /// Isolate from Update Diagnosis: `feature` (a sketch or a linked
    /// in-context feature) forgets the geometry it followed.
    Isolate {
        feature: FeatureId,
    },
    /// A change of a product or a pick in its tree (asm_journal.rs).
    Product {
        edit: crate::asm_journal::ProductStep,
    },
    /// The graph of an Artisan feature was changed (artisan-core.md §6).
    Artisan {
        feature: crate::doc::FeatureId,
        edit: crate::artisan::ArtisanEdit,
    },
    /// Tools > Macros: a macro is kept in the part, or taken out of it
    /// (no text). Never part of a macro.
    KeepMacro {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// What follows, up to the end of the group, is one undo step: the run of
    /// a macro (docs/design/macros.md).
    GroupStart,
    GroupEnd,
    /// What the group made so far is the result of a plugin, which is
    /// remembered with the values of its dialog (docs/design/
    /// plugin-results.md). Never part of a macro.
    RememberResult {
        result: crate::plugin_result::PluginResult,
    },
    /// Such a result was made again with other values: the features as they
    /// are now, so that it needs no plugin. Never part of a macro.
    ChangeResult {
        change: Box<crate::plugin_result::ResultChange>,
    },
    /// A plugin computed something that is kept in the part, new or in the
    /// place of the one with its id (docs/design/plugin-computations.md).
    /// Never part of a macro.
    KeepComputation {
        computation: Box<crate::computation::Computation>,
    },
    /// Such a computation is taken out. Never part of a macro.
    ForgetComputation {
        id: u64,
    },
    /// A shape a generator gave, with all it is made of (docs/design/
    /// generators.md). Never part of a macro.
    AddShape {
        name: String,
        shape: Box<crate::doc::FeatureKind>,
    },
    /// A design graph was changed (design-loop.md).
    Graph {
        edit: crate::design_loop::LoopEdit,
    },
    /// The block diagram of a study was changed (block-diagrams.md).
    Diagram {
        study: crate::analysis::ItemId,
        edit: crate::artisan::ArtisanEdit,
    },
}

impl Step {
    /// Is it a pick in the view or the tree?
    pub(crate) fn is_pick(&self) -> bool {
        matches!(
            self,
            Step::Click { .. }
                | Step::ClickSub { .. }
                | Step::ClickElement { .. }
                | Step::ClickPoint { .. }
                | Step::ClickFrame { .. }
                | Step::ClickConstraint { .. }
                | Step::SelectTrapped { .. }
                | Step::ClickEmpty
        )
    }

    /// The line this step is written as.
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{\"step\":\"note\"}".into())
    }
}

/// Why a journal text was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum JournalError {
    /// No header line: the text is not a journal.
    NotAJournal,
    /// Written by a newer version of the program.
    Newer { found: u64 },
    /// A step line that cannot be read (1-based line number in the text).
    Line { line: usize, message: String },
}

impl JournalError {
    /// The reason in words, in `lang`.
    pub fn text(&self, lang: crate::i18n::Lang) -> String {
        use crate::i18n::tr;
        match self {
            JournalError::NotAJournal => tr(lang, "journal_err_not").to_owned(),
            JournalError::Newer { found } => tr(lang, "journal_err_newer")
                .replace("{}", &found.to_string())
                .replace("{v}", &VERSION.to_string()),
            JournalError::Line { line, message } => tr(lang, "journal_err_line")
                .replace("{}", &line.to_string())
                .replace("{m}", message),
        }
    }
}

/// The steps of a session, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Journal {
    /// What it was recorded on; absent in parts of a journal.
    pub start: Option<Start>,
    pub steps: Vec<Step>,
}

impl Journal {
    pub fn new() -> Journal {
        Journal::default()
    }

    /// The text form: the header line, then a line per step, each ending in a
    /// newline.
    pub fn text(&self) -> String {
        let start = self.start.as_ref().and_then(|s| {
            let text = serde_json::to_string(s).ok()?;
            Some(format!(",\"start\":{text}"))
        });
        let start = start.unwrap_or_default();
        let mut out = format!("{{\"{HEADER_KEY}\":{VERSION}{start}}}\n");
        for step in &self.steps {
            out.push_str(&step.text());
            out.push('\n');
        }
        out
    }

    /// Reads the text form. Blank lines are ignored. An unknown kind of step,
    /// a missing field or a header of a newer version is an error.
    pub fn parse(text: &str) -> Result<Journal, JournalError> {
        let mut lines = crate::format::without_bom(text)
            .lines()
            .enumerate()
            .map(|(i, l)| (i + 1, l.trim()))
            .filter(|(_, l)| !l.is_empty());
        let (_, header) = lines.next().ok_or(JournalError::NotAJournal)?;
        let header: serde_json::Value =
            serde_json::from_str(header).map_err(|_| JournalError::NotAJournal)?;
        let version = header
            .get(HEADER_KEY)
            .and_then(serde_json::Value::as_u64)
            .ok_or(JournalError::NotAJournal)?;
        if version > u64::from(VERSION) {
            return Err(JournalError::Newer { found: version });
        }
        // Versions start at 1: a version 0 was never written.
        if version == 0 {
            return Err(JournalError::NotAJournal);
        }
        // One that cannot be read is left out: the steps are the journal.
        let start = header
            .get("start")
            .and_then(|s| serde_json::from_value(s.clone()).ok());
        let mut steps = Vec::new();
        for (line, text) in lines {
            let step = serde_json::from_str(text).map_err(|e| JournalError::Line {
                line,
                message: e.to_string(),
            })?;
            steps.push(step);
        }
        Ok(Journal { start, steps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Journal {
        Journal {
            start: None,
            steps: vec![
                Step::Note {
                    text: "new document".into(),
                },
                Step::Run {
                    command: "sketch".into(),
                    sticky: false,
                },
                Step::Click {
                    feature: FeatureId(1),
                    additive: true,
                    at: Some([0.1, 1.0 / 3.0, -2.5e-9]),
                },
                Step::Point {
                    x: 0.1 + 0.2,
                    y: 1e21,
                    tol: 0.0,
                },
                Step::Set {
                    key: "f_length".into(),
                    value: Val::Length {
                        v: 10.000000000000002,
                    },
                },
                Step::Set {
                    key: "f_profile".into(),
                    value: Val::Slot {
                        filled: Some(PickRec::Feature {
                            feature: FeatureId(2),
                        }),
                        active: true,
                    },
                },
                Step::Live {
                    key: "lf_width".into(),
                    value: None,
                    hold: false,
                },
                Step::Ok,
            ],
        }
    }

    #[test]
    fn text_to_journal_to_text_is_identical_and_numbers_are_exact() {
        let journal = sample();
        let text = journal.text();
        assert!(text.starts_with("{\"openkangal_journal\":1}\n"));
        let back = Journal::parse(&text).expect("reads");
        assert_eq!(back, journal);
        assert_eq!(back.text(), text);
    }

    #[test]
    fn garbage_a_newer_version_and_unknown_steps_are_errors() {
        assert_eq!(Journal::parse(""), Err(JournalError::NotAJournal));
        assert_eq!(Journal::parse("hello"), Err(JournalError::NotAJournal));
        assert_eq!(Journal::parse("{\"a\":1}"), Err(JournalError::NotAJournal));
        assert_eq!(
            Journal::parse("{\"openkangal_journal\":2}\n"),
            Err(JournalError::Newer { found: 2 })
        );
        // Version 0 was never written.
        assert_eq!(
            Journal::parse("{\"openkangal_journal\":0}\n"),
            Err(JournalError::NotAJournal)
        );
        assert!(matches!(
            Journal::parse("{\"openkangal_journal\":1}\n{\"step\":\"fly\"}\n"),
            Err(JournalError::Line { line: 2, .. })
        ));
        assert!(matches!(
            Journal::parse("{\"openkangal_journal\":1}\n\n{\"step\":\"point\",\"x\":1}\n"),
            Err(JournalError::Line { line: 3, .. })
        ));
        assert!(matches!(
            Journal::parse("{\"openkangal_journal\":1}\n{{{\n"),
            Err(JournalError::Line { line: 2, .. })
        ));
    }
}
