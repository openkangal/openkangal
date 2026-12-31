// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialog of a plugin's command. OK leaves the script with the values of
//! the rows to the program, which runs it as one undo step.

use crate::computing::{Computing, FORGET, SAVE};
use crate::manifest::{Command as Description, Manifest, RowKind};
use crate::rows::{drawn, shown, Described, Held};
use crate::when;
use kangal_core::command::{
    Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick, Request, SelItem,
};
use kangal_core::doc::FeatureId;
use kangal_core::i18n::{tr, Lang};
use kangal_core::kernel::geom::Mesh;
use kangal_core::plugin_result::PluginResult;
use kangal_core::plugin_script::{ProgramCall, ScriptCall, Sweep, Trial, ERR_BY_HAND, REPLACE_ROW};
use kangal_core::units::Quantity;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The row that says another version made what the dialog changes.
pub(crate) const OTHER_VERSION: &str = "f_plugin_other_version";

/// The row that says why the script would stop with the values of now.
pub(crate) const PROBLEM: &str = "f_plugin_problem";

/// The row with what the script prints: sizes, a check, a list.
pub(crate) const SAYS: &str = "f_plugin_says";

/// A last trial that took longer (ms) makes the next one wait for Preview.
const SLOW: f64 = 1_000.0;

/// A command as it is described; lives as long as the program.
pub(crate) struct Ready {
    pub id: &'static str,
    pub plugin: &'static Manifest,
    pub what: &'static Description,
    pub script: &'static str,
    /// A generator's program in the script's place.
    pub program: Option<ProgramCall>,
    /// The files of functions it shares: name and text.
    pub shared: Vec<(String, String)>,
    pub tables: BTreeMap<String, String>,
    pub rows: Vec<Described>,
}

struct Dialog {
    of: &'static Ready,
    held: Vec<Held>,
    shown: Vec<Option<Pick>>,
    /// The box the next pick fills.
    active: Option<usize>,
    refused: bool,
    /// Opened on what it made before.
    again: Option<Again>,
    /// What the last trial was of, and its outcome.
    tried: Option<(Tried, Option<Trial>)>,
    slow: bool,
    /// The language of its lists.
    lang: Lang,
    /// What its script shows, varies and keeps.
    computing: Computing,
}

/// The values, what is varied, and the state of the part.
type Tried = (Vec<Held>, Option<Sweep>, u64, usize);

/// A result made before.
struct Again {
    /// A feature of it.
    at: FeatureId,
    /// The version that made it, when it is another one.
    other: Option<String>,
    /// What was changed by hand since, by name; OK replaces it only when
    /// the user says so.
    changed: Vec<String>,
    replace: bool,
}

/// The row that names what was changed by hand.
pub(crate) const BY_HAND: &str = "f_plugin_by_hand";

/// Makes the dialog of command `id`.
pub(crate) fn create(id: &'static str, _cx: &Cx) -> Option<Box<dyn Command>> {
    crate::module::command(id).map(|of| Box::new(Dialog::new(of)) as Box<dyn Command>)
}

/// The dialog that made `result`, with the values it was given, to change
/// them; `at` is a feature of the result.
pub(crate) fn reopen(
    cx: &mut Cx,
    result: &PluginResult,
    at: FeatureId,
) -> Option<Box<dyn Command>> {
    let mut dialog = Dialog::new(crate::module::command_of(result)?);
    for (d, held) in dialog.of.rows.iter().zip(&mut dialog.held) {
        // A row another version did not have keeps its first value.
        if let Some(row) = result.rows.iter().find(|r| r.row == d.name) {
            held.remember(d, row);
        }
    }
    dialog.active = None;
    let version = &dialog.of.plugin.version;
    dialog.again = Some(Again {
        at,
        other: (*version != result.version).then(|| result.version.clone()),
        changed: cx.doc.changed_by_hand(at),
        replace: false,
    });
    Some(Box::new(dialog))
}

impl Dialog {
    fn new(of: &'static Ready) -> Dialog {
        let picks = |r: &Described| r.row.kind == RowKind::Pick;
        let mut dialog = Dialog {
            held: of.rows.iter().map(Held::first).collect(),
            shown: vec![None; of.rows.len()],
            active: of.rows.iter().position(picks),
            refused: false,
            again: None,
            tried: None,
            slow: false,
            lang: Lang::default(),
            computing: Computing::new(of),
            of,
        };
        dialog.keep_active();
        dialog
    }

    /// May the pick stand in a box? A result is not made from itself.
    fn may_use(&self, cx: &Cx, item: &SelItem) -> bool {
        let used = match item {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => *f,
            SelItem::Element { sketch, .. } => *sketch,
            _ => return true,
        };
        let again = self.again.as_ref();
        again.is_none_or(|a| cx.doc.result_may_use(a.at, used))
    }

    /// What the part is to remember.
    fn result(&self) -> PluginResult {
        let rows = self.of.rows.iter().zip(&self.held);
        PluginResult {
            plugin: self.of.plugin.id.clone(),
            plugin_name: self.of.plugin.name.clone(),
            version: self.of.plugin.version.clone(),
            command: self.of.what.id.clone(),
            command_name: self.of.what.name.clone(),
            rows: rows.filter_map(|(d, held)| held.kept(d)).collect(),
            ..PluginResult::default()
        }
    }

    /// What OK leaves to the program.
    fn call(&self) -> ScriptCall {
        // A row that is not there has no value.
        let mut values: Map<String, Value> = (self.of.rows.iter())
            .filter(|d| d.row.kind != RowKind::Heading)
            .map(|d| (d.name.clone(), Value::Null))
            .collect();
        for (_, d, held) in self.rows() {
            if let Some(value) = values.get_mut(&d.name) {
                *value = held.value(d);
            }
        }
        ScriptCall {
            name: self.of.what.name.clone(),
            text: self.of.script.to_owned(),
            values,
            shared: self.of.shared.clone(),
            tables: self.of.tables.clone(),
            may: self.of.plugin.may(),
            result: self.result(),
            again: self.again.as_ref().map(|a| a.at),
            replace: self.again.as_ref().is_some_and(|a| a.replace),
            program: self.of.program.clone(),
            computes: self.of.what.computes,
            keeps: self.computing.keeps(),
            sweep: self.sweep(),
        }
    }

    /// The row that is varied, while it is there.
    fn sweep(&self) -> Option<Sweep> {
        let there = when::there(&self.of.rows, &self.held);
        self.computing.sweep(|i| there[i])
    }

    /// The outcome of a script that got to its end.
    fn shown(&self) -> Option<&Trial> {
        self.outcome().filter(|t| t.problem.is_none())
    }

    /// The version that made what the dialog is on, when it is another one.
    fn other(&self) -> Option<&str> {
        let again = self.again.as_ref().and_then(|a| a.other.as_deref());
        again.or(self.computing.other.as_deref())
    }

    /// The result, when something of it was changed by hand.
    fn changed(&self) -> Option<&Again> {
        self.again.as_ref().filter(|a| !a.changed.is_empty())
    }

    /// The outcome of the script with the values of now, if it was tried.
    fn outcome(&self) -> Option<&Trial> {
        self.tried.as_ref()?.1.as_ref()
    }

    /// Why the script would stop, in its words.
    fn problem(&self) -> Option<&str> {
        self.outcome()?.problem.as_deref()
    }

    fn at(&self, key: &str) -> Option<usize> {
        self.of.rows.iter().position(|r| r.key == key)
    }

    /// The rows that are there now, with what they hold.
    fn rows(&self) -> impl Iterator<Item = (usize, &'static Described, &Held)> {
        let there = when::there(&self.of.rows, &self.held);
        let rows = self.of.rows.iter().zip(&self.held).enumerate();
        rows.filter(move |(i, _)| there[*i])
            .map(|(i, (d, held))| (i, d, held))
    }

    /// The next box that is empty, from the one after `at`.
    fn next_empty(&self, at: usize) -> Option<usize> {
        let empty = |h: &Held| matches!(h, Held::Pick(p) if p.is_empty());
        let empty = self.rows().filter(|(_, _, h)| empty(h));
        let empty: Vec<usize> = empty.map(|(i, ..)| i).filter(|i| *i != at).collect();
        let after = empty.iter().find(|i| **i > at);
        after.or(empty.first()).copied()
    }

    /// A box that is no longer there gives the next pick to another one.
    fn keep_active(&mut self) {
        let Some(at) = self.active else { return };
        let boxes = self.rows().filter(|(_, _, h)| matches!(h, Held::Pick(_)));
        let boxes: Vec<usize> = boxes.map(|(i, ..)| i).collect();
        if !boxes.contains(&at) {
            self.active = self.next_empty(at).or(boxes.first().copied());
        }
    }
}

impl Command for Dialog {
    fn id(&self) -> &'static str {
        self.of.id
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Some(i) if self.held[i] == Held::Pick(Vec::new()) => self.of.rows[i].wrong,
            _ => "prompt_plugin",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.active.and_then(|i| self.of.rows[i].filter()),
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.computing.sync(cx);
        if crate::is_on(&self.of.plugin.id) {
            Ok(Flow::Continue)
        } else {
            Err("err_plugin_off")
        }
    }

    fn needs_view(&self) -> bool {
        self.active.is_some()
    }

    fn held(&self) -> Vec<SelItem> {
        let picks = self.rows().filter_map(|(_, _, h)| match h {
            Held::Pick(items) => Some(items.clone()),
            _ => None,
        });
        picks.flatten().collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.computing.push_first(&mut out);
        if self.other().is_some() {
            out.push(Field {
                key: OTHER_VERSION,
                value: FieldValue::Text,
            });
        }
        if let Some(again) = self.changed() {
            out.push(Field {
                key: BY_HAND,
                value: FieldValue::Text,
            });
            out.push(Field {
                key: REPLACE_ROW,
                value: FieldValue::Bool(again.replace),
            });
        }
        for (i, d, held) in self.rows() {
            out.push(Field {
                key: d.key,
                value: held.field(d, self.shown[i], self.active == Some(i)),
            });
            if let Held::File(Some(_)) = held {
                out.push(Field {
                    key: d.file,
                    value: FieldValue::Text,
                });
            }
        }
        if self.problem().is_some() {
            out.push(Field {
                key: PROBLEM,
                value: FieldValue::Text,
            });
        } else if self.outcome().is_some_and(|t| !t.said.is_empty()) {
            out.push(Field {
                key: SAYS,
                value: FieldValue::Text,
            });
        }
        let there = when::there(&self.of.rows, &self.held);
        self.computing.push_last(&there, self.shown(), &mut out);
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (REPLACE_ROW, FieldValue::Bool(on), Some(again)) = (key, &value, &mut self.again) {
            again.replace = *on;
            return;
        }
        if self.computing.set(key, &value, &self.held) {
            return;
        }
        let Some(i) = self.at(key) else { return };
        if let (Held::Pick(items), FieldValue::Slot { filled, active }) =
            (&mut self.held[i], &value)
        {
            if filled.is_none() {
                items.clear();
                self.shown[i] = None;
            }
            if *active {
                self.active = Some(i);
            }
            return;
        }
        self.held[i].take(&self.of.rows[i], &value);
        self.keep_active();
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(i) = self.active else {
            return Flow::Continue;
        };
        let taken = self.of.rows[i]
            .filter()
            .is_some_and(|f| cx.accepts(f, item));
        self.refused = !taken || !self.may_use(cx, item) || shown(cx, item).is_none();
        let many = self.of.rows[i].row.many;
        let Held::Pick(items) = &mut self.held[i] else {
            return Flow::Continue;
        };
        if self.refused {
            return Flow::Continue;
        }
        if !many {
            *items = vec![item.clone()];
        } else if let Some(at) = items.iter().position(|h| h == item) {
            // A second click takes it out.
            items.remove(at);
        } else {
            items.push(item.clone());
        }
        self.shown[i] = drawn(cx, items);
        // A box for many goes on taking.
        if !many {
            self.active = self.next_empty(i).or(Some(i));
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        let refused = std::mem::take(&mut self.refused);
        let i = self.active.filter(|_| refused)?;
        Some(self.of.rows[i].wrong)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if self.computing.select(cx, key, row, &mut self.held) {
            self.sync(cx);
            self.keep_active();
        }
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        match self.at(key) {
            Some(i) => self.of.rows[i].quantity,
            None => self.computing.quantity(key),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.computing.list(key, self.lang, self.shown())
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        self.computing.columns(key, lang, self.shown())
    }

    fn chart(&self, key: &str) -> Chart {
        self.computing.chart(key, self.shown())
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.computing.sync(cx);
        for (held, box_) in self.held.iter_mut().zip(&mut self.shown) {
            if let Held::Pick(items) = held {
                *box_ = drawn(cx, items);
            }
        }
    }

    fn to_try(&mut self, cx: &Cx) -> Option<ScriptCall> {
        // A generator may work for hours: only OK starts it.
        if self.of.program.is_some() {
            return None;
        }
        // A sketch in edit is not in the copy.
        let computes = self.of.what.computes;
        let shows = computes || cx.doc.is_part() && cx.active_sketch.is_none();
        if !shows || !self.rows().all(|(_, d, held)| held.is_good(d)) {
            self.tried = None;
            return None;
        }
        let steps = (cx.doc.steps_taken(), cx.doc.undo_depth());
        let now = (self.held.clone(), self.sweep(), steps.0, steps.1);
        match &self.tried {
            Some((of, Some(_))) if *of == now => return None,
            _ => self.tried = Some((now, None)),
        }
        // The preview shows it before the user agrees.
        Some(ScriptCall {
            replace: true,
            keeps: None,
            ..self.call()
        })
    }

    fn tried(&mut self, outcome: Trial) {
        self.slow = outcome.ms > SLOW;
        if let Some((_, known)) = &mut self.tried {
            *known = Some(outcome);
        }
    }

    fn slow_to_try(&self) -> bool {
        self.slow
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        match &self.tried.as_ref()?.1 {
            Some(_) if self.of.what.computes => None,
            Some(t) => Some(t.mesh.clone()).filter(|_| t.problem.is_none()),
            // Not tried yet: there may be something to see.
            None => Some(Mesh::default()),
        }
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.outcome()?.replaces
    }

    fn preview_replaces_all(&self) -> bool {
        self.outcome().is_some_and(|t| t.replaces_all)
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE {
            cx.file_request = self.shown().map(|t| self.computing.save(t));
            return Ok(Flow::Continue);
        }
        if key == FORGET {
            let Some(keeps) = self.computing.forgets() else {
                return Ok(Flow::Continue);
            };
            cx.script = Some(ScriptCall {
                keeps: Some(keeps),
                ..self.call()
            });
            return Ok(Flow::Finish);
        }
        let file = self.at(key).map(|i| &self.of.rows[i]);
        if let Some(d) = file.filter(|d| d.row.kind == RowKind::File) {
            cx.file_request = Some(FileRequest::Text {
                field: d.key,
                extensions: d.endings,
            });
        }
        Ok(Flow::Continue)
    }

    fn file_chosen(&mut self, key: &str, location: &str) {
        let name = location.rsplit(['/', '\\']).next().unwrap_or(location);
        if let Some(i) = self.at(key) {
            if let Held::File(f) = &mut self.held[i] {
                *f = Some((name.to_owned(), String::new()));
            }
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == OTHER_VERSION {
            let other = self.other().unwrap_or("?");
            let text = tr(lang, "plugin_other_version").replacen("{}", other, 1);
            return text.replacen("{}", &self.of.plugin.version, 1);
        }
        if key == BY_HAND {
            let names = self.changed().map(|a| a.changed.join(", "));
            let text = tr(lang, "plugin_by_hand");
            return names.map_or_else(String::new, |n| text.replacen("{}", &n, 1));
        }
        if key == PROBLEM {
            return self.problem().unwrap_or_default().to_owned();
        }
        if key == SAYS {
            return self
                .outcome()
                .map_or_else(String::new, |t| t.said.join("\n"));
        }
        if let Some(text) = self.computing.text(key, self.shown()) {
            return text;
        }
        let rows = self.of.rows.iter().zip(&self.held);
        let mut found = rows.filter_map(|(d, held)| match held {
            Held::Text(t) if d.key == key => Some(t.clone()),
            Held::File(Some((name, _))) if d.file == key => Some(name.clone()),
            _ => None,
        });
        found.next().unwrap_or_default()
    }

    fn multiline(&self, key: &str) -> bool {
        key == SAYS
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if self.computing.set_text(key, text) {
            return Ok(());
        }
        let Some(i) = self.at(key) else {
            return Ok(());
        };
        match &mut self.held[i] {
            Held::Text(t) => *t = text.to_owned(),
            Held::File(f) => {
                let name = f.take().map_or_else(|| "text".to_owned(), |f| f.0);
                *f = Some((name, text.to_owned()));
            }
            _ => {}
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some((_, d, _)) = self.rows().find(|(_, d, held)| !held.is_good(d)) {
            return Err(d.wrong);
        }
        // The dialog stays open with its values, and says why.
        if self.problem().is_some() {
            return Err("err_plugin_values");
        }
        if self.changed().is_some_and(|a| !a.replace) {
            return Err(ERR_BY_HAND);
        }
        if let Some(why) = self.computing.refusal() {
            return Err(why);
        }
        cx.script = Some(self.call());
        Ok(Flow::Finish)
    }
}
