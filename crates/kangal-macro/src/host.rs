// SPDX-License-Identifier: AGPL-3.0-or-later
//! The functions a macro has beyond counting. What changes the document is a
//! step of the journal and goes through the workspace like a user's.

use crate::json::to_json;
use crate::names::{face, feature, map, meet, FEATURE};
use crate::outside::Given;
use crate::questions::Question;
use crate::rows::{is_number, row_value, text, value_of};
use crate::{model, steps};
use kangal_core::command::{cell_name, FieldValue, FileRequest};
use kangal_core::computation::Shown;
use kangal_core::doc::FeatureId;
use kangal_core::journal::{PickRec, Settings, Step, Val};
use kangal_core::plugin_script::May;
use kangal_core::workspace::Workspace;
use kangal_script::{Host, Object, Reply, Value};
use std::collections::BTreeMap;

/// The functions that are no plain step.
const OWN: [&str; 32] = [
    "set",
    "box",
    "formula",
    "settings",
    "live",
    "rad",
    "ask",
    "feature",
    "made",
    "object",
    "features",
    "selected",
    "face",
    "edge",
    "vertex",
    "parameter",
    "parameters",
    "change",
    "rename",
    "measure",
    "value",
    "table",
    "save_file",
    "has_command",
    "rows",
    "row",
    "shown",
    "free_name",
    "place",
    "show_result",
    "show_table",
    "show_chart",
];

/// Every function of a macro beyond those of the language itself.
pub fn functions() -> impl Iterator<Item = &'static str> {
    OWN.into_iter().chain(steps::STEPS.iter().map(|s| s.name))
}

/// What a run knows between its slices.
pub(crate) struct Known {
    /// Features from this id on were made by the run.
    pub first: u64,
    /// What the run made so far, also what is gone again: id and kind.
    pub made: BTreeMap<u64, &'static str>,
    pub answers: BTreeMap<String, Value>,
    /// A question without an answer: the run waits.
    pub open: Option<Question>,
    /// The settings of the user while the macro has others, and those.
    pub settings: Option<(Settings, Settings)>,
    /// What the dialog of a plugin's command gave.
    pub values: BTreeMap<String, Value>,
    /// The tables of the plugin, as text.
    pub tables: BTreeMap<String, String>,
    pub may: May,
    /// What a generator gave, for `place`, and the features picked in its
    /// dialog, by row.
    pub given: Vec<Given>,
    pub picked: BTreeMap<String, Vec<FeatureId>>,
    /// What a plugin showed; `None`: a macro, which has no dialog for it.
    pub shown: Option<Shown>,
    /// A file the run offers, once it has ended.
    pub file: Option<FileRequest>,
}

pub(crate) struct Bridge<'a> {
    pub ws: &'a mut Workspace,
    pub known: &'a mut Known,
}

impl Bridge<'_> {
    fn step(&mut self, step: &Step) -> Result<(), String> {
        if !self.known.may.change {
            return Err("this plugin may not change the document".into());
        }
        if let Step::Run { command, .. } | Step::SwitchMode { command } = step {
            may_run(command)?;
        }
        self.ws.step(step)?;
        // A double click, a mode or a command that starts another one may
        // have opened what is closed to macros.
        if let Some(id) = self.ws.active_id() {
            let known = kangal_core::workbench::command_info(id).is_some();
            if known && !kangal_core::runs_in_macro(id) {
                self.ws.cancel();
                return may_run(id);
            }
        }
        for f in &self.ws.cx.doc.state.features {
            if f.id.0 >= self.known.first {
                self.known.made.insert(f.id.0, f.kind.tag());
            }
        }
        Ok(())
    }

    /// Step `name` of the table with the values of a call.
    fn table_step(&mut self, name: &str, arguments: &[Value]) -> Result<(), String> {
        let Some(step) = steps::find(name) else {
            return Err(format!("there is no function {name}"));
        };
        let mut entries = serde_json::Map::new();
        for (i, value) in arguments.iter().enumerate() {
            let last = i + 1 == arguments.len();
            let key = step.values.get(i).copied();
            match (key, value) {
                // The rest by name, in a map at the end.
                (key, Value::Map(rest)) if last && is_rest(key, value) => {
                    for (key, value) in rest.entries() {
                        if &**key == "step" {
                            return Err(format!("{name}: a step is not named in the map"));
                        }
                        entries.insert(key.to_string(), to_json(key, value)?);
                    }
                }
                (Some(key), value) => {
                    entries.insert(key.into(), to_json(key, value)?);
                }
                (None, _) => {
                    let most = step.values.len();
                    return Err(format!("{name} takes {most} values"));
                }
            }
        }
        if step.values.contains(&"tol") && !entries.contains_key("tol") {
            entries.insert("tol".into(), 0.into());
        }
        // Last, so that nothing of the call stands in its place.
        entries.insert("step".into(), name.into());
        let read: Step = serde_json::from_value(serde_json::Value::Object(entries))
            .map_err(|e| format!("{name}({}): {e}", step.values.join(", ")))?;
        let kind = serde_json::to_value(&read).map_err(|e| e.to_string())?;
        if kind.get("step").and_then(|s| s.as_str()) != Some(name) {
            return Err(format!("{name} makes a step of another kind"));
        }
        self.step(&read)
    }

    /// `set(row, value)`: the row says what kind of value it takes.
    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        let key = key.to_owned();
        let value = match self.ws.field_now(&key) {
            None if cell_name(&key).is_some() => Val::Text { v: text(value)? },
            None => return Err(self.no_row(&key)),
            Some(FieldValue::Button { .. }) => return self.step(&Step::Press { key }),
            Some(FieldValue::List { .. }) if value.as_text().is_some() => Val::List {
                selected: Some(self.row_named(&key, &text(value)?)?),
            },
            Some(row) => match value {
                Value::Text(formula) if is_number(&row) => Val::Formula {
                    text: formula.to_string(),
                },
                value => row_value(&row, value).map_err(|e| format!("{key} {e}"))?,
            },
        };
        self.step(&Step::Set { key, value })
    }

    /// The cells of list `key` of the dialog, as they are shown.
    fn cells(&self, key: &str) -> Vec<Vec<String>> {
        let rows = self.ws.list_rows(key).into_iter();
        let cells = |t: String| t.split('\t').map(str::to_owned).collect();
        rows.map(|r| cells(r.text.unwrap_or_else(|| r.key.to_owned())))
            .collect()
    }

    /// The row of list `key` whose first cell is `name`.
    fn row_named(&self, key: &str, name: &str) -> Result<usize, String> {
        let rows = self.cells(key);
        let is = |r: &Vec<String>| r.first().is_some_and(|c| c.trim() == name.trim());
        let found = rows.iter().position(is);
        found.ok_or_else(|| format!("{key} has no row called {name}"))
    }

    /// `settings(#{...})`: the settings the steps were recorded with, for as
    /// long as the macro runs. What is left out stays as it is.
    fn settings(&mut self, changes: &Value) -> Result<(), String> {
        let wrong = |e: serde_json::Error| format!("settings: {e}");
        let serde_json::Value::Object(changes) = to_json("", changes)? else {
            return Err("settings needs a map: settings(#{snap: false})".into());
        };
        let own = Settings::of(self.ws);
        let mut all = serde_json::to_value(&own).map_err(wrong)?;
        for (key, value) in changes {
            match all.get_mut(&key) {
                Some(old) => *old = value,
                None => return Err(format!("there is no setting {key}")),
            }
        }
        let settings: Settings = serde_json::from_value(all).map_err(wrong)?;
        self.step(&Step::Settings { settings })?;
        let own = self.known.settings.take().map_or(own, |(own, _)| own);
        self.known.settings = Some((own, Settings::of(self.ws)));
        Ok(())
    }

    fn no_row(&self, key: &str) -> String {
        let Some(rows) = self.ws.dialog() else {
            return format!("no dialog is open, so there is no row {key}");
        };
        let rows: Vec<&str> = rows.iter().map(|r| r.key).collect();
        format!("the dialog has no row {key}; it has {}", rows.join(", "))
    }

    /// `box(row, what, active)`: fills a selection box or empties it.
    fn fill_box(&mut self, key: &str, what: &Value, active: bool) -> Result<(), String> {
        let wrong = |_| "this cannot stand in a selection box".to_owned();
        let filled = match what {
            Value::Nil => None,
            Value::Object(o) if o.kind == FEATURE => {
                let feature = FeatureId(o.id);
                Some(PickRec::Feature { feature })
            }
            Value::Map(m) if m.entries().contains_key("Face") => {
                let face = serde_json::from_value(to_json("face", what)?).map_err(wrong)?;
                Some(PickRec::Face { face })
            }
            other => Some(serde_json::from_value(to_json("", other)?).map_err(wrong)?),
        };
        let value = Val::Slot { filled, active };
        let key = key.to_owned();
        self.step(&Step::Set { key, value })
    }

    fn live(&mut self, key: &str, value: &Value, hold: bool) -> Result<(), String> {
        let fields = self.ws.live_fields();
        let Some(field) = fields.iter().find(|f| f.key == key) else {
            let keys: Vec<&str> = fields.iter().map(|f| f.key).collect();
            let keys = keys.join(", ");
            return Err(format!(
                "there is no value field {key} now; there are: {keys}"
            ));
        };
        let value = match value {
            Value::Nil => None,
            v => Some(row_value(&field.value, v).map_err(|e| format!("{key} {e}"))?),
        };
        let key = key.to_owned();
        self.step(&Step::Live { key, value, hold })
    }

    /// `made(kind, n)`, `made(n)`: what the run made, in its order.
    fn made(&self, arguments: &[Value]) -> Result<Value, String> {
        if let Some(n) = arguments.first().and_then(Value::as_whole) {
            let n = u64::try_from(n - 1).map_err(|_| "made counts from 1")?;
            return Ok(feature(self.known.first + n));
        }
        let kind = argument_text(arguments, 0, "made")?;
        let n = whole_or(arguments.get(1), 1)?;
        let mut alike = self.known.made.iter().filter(|(_, k)| **k == kind);
        match alike.nth(n.saturating_sub(1)) {
            Some((id, _)) => Ok(feature(*id)),
            None => {
                let mut kinds: Vec<&str> = self.known.made.values().copied().collect();
                kinds.sort_unstable();
                kinds.dedup();
                let made = match kinds.is_empty() {
                    true => "nothing yet".to_owned(),
                    false => kinds.join(", "),
                };
                Err(format!(
                    "this run has not made {n} of the kind {kind}; it has made {made}"
                ))
            }
        }
    }

    fn ask(&mut self, arguments: &[Value]) -> Result<Reply, String> {
        let question = Question::read(arguments)?;
        match self.known.answers.get(&question.text) {
            Some(answer) => match question.refusal(answer) {
                Some(why) => Err(why),
                None => Ok(Reply::Value(answer.clone())),
            },
            None => {
                self.known.open = Some(question);
                Ok(Reply::Wait)
            }
        }
    }

    /// Properties with a new name, as the user would give it.
    fn rename(&mut self, id: u64, name: &str) -> Result<(), String> {
        self.step(&Step::ClickEmpty)?;
        self.step(&Step::Click {
            feature: FeatureId(id),
            additive: false,
            at: None,
        })?;
        self.step(&Step::Run {
            command: "rename".into(),
            sticky: false,
        })?;
        self.step(&Step::Set {
            key: "p_name".into(),
            value: Val::Text { v: name.into() },
        })?;
        self.step(&Step::Ok)?;
        self.step(&Step::ClickEmpty)
    }

    fn own(&mut self, name: &str, a: &[Value]) -> Result<Reply, String> {
        let nil = Value::Nil;
        let given = |i: usize| a.get(i).unwrap_or(&nil);
        match name {
            "set" => self.set(argument_text(a, 0, name)?, given(1))?,
            "box" => {
                let active = given(2).as_bool().unwrap_or(true);
                self.fill_box(argument_text(a, 0, name)?, given(1), active)?;
            }
            "formula" => {
                let key = argument_text(a, 0, name)?.to_owned();
                let text = argument_text(a, 1, name)?.to_owned();
                let value = Val::Formula { text };
                self.step(&Step::Set { key, value })?;
            }
            "settings" => self.settings(given(0))?,
            "live" => {
                let hold = given(2).as_bool().unwrap_or(false);
                self.live(argument_text(a, 0, name)?, given(1), hold)?;
            }
            "change" => {
                let parameter = argument_text(a, 0, name)?;
                let value = argument_number(a, 1, name)?;
                let (target, value) = model::parameter_target(self.ws, parameter, value)?;
                self.step(&Step::SetParameter {
                    target,
                    value: Some(value),
                    formula: None,
                    text: None,
                })?;
            }
            "rename" => self.rename(argument_feature(a, 0, name)?, argument_text(a, 1, name)?)?,
            "ask" => return self.ask(a),
            "save_file" => self.save_file(a)?,
            "place" => return self.place(whole_or(a.first(), 1)?).map(Reply::Value),
            "show_result" | "show_table" | "show_chart" => {
                let shown = self.known.shown.as_mut();
                let none = || format!("{name} is for plugins, which have a dialog; print instead");
                crate::shown::show(shown.ok_or_else(none)?, name, a)?;
            }
            _ => return self.read(name, a).map(Reply::Value),
        }
        Ok(Reply::Value(Value::Nil))
    }

    /// `save_file(name, extension, text)`: offers a file; the user chooses
    /// where, or that there is none.
    fn save_file(&mut self, a: &[Value]) -> Result<(), String> {
        /// Texts and data, nothing a computer would run: pages and pictures
        /// that may hold scripts (html, svg) are not among them.
        const EXTENSIONS: [&str; 10] = [
            "txt", "csv", "json", "xml", "md", "dxf", "gcode", "nc", "tap", "dat",
        ];
        if !self.known.may.save {
            return Err("this plugin may not save files".into());
        }
        let name = argument_text(a, 0, "save_file")?;
        let wanted = argument_text(a, 1, "save_file")?;
        let known = EXTENSIONS.into_iter().find(|e| *e == wanted);
        let Some(extension) = known else {
            let all = EXTENSIONS.join(", ");
            return Err(format!(
                "files of the kind {wanted} are not saved; there are {all}"
            ));
        };
        if self.known.file.is_some() {
            return Err("one run saves one file".into());
        }
        self.known.file = Some(FileRequest::Export {
            name: name.replace(['/', '\\', ':'], "_"),
            extension,
            bytes: argument_text(a, 2, "save_file")?.as_bytes().to_vec(),
        });
        Ok(())
    }

    /// `place(n)`: takes shape `n` of a generator into the part.
    fn place(&mut self, n: usize) -> Result<Value, String> {
        let given = self.known.given.get(n - 1).cloned();
        let given = given.ok_or_else(|| match self.known.given.len() {
            0 => "only the steps of a generator that gave shapes place them".to_owned(),
            count => format!("there is no shape {n}; the generator gave {count}"),
        })?;
        let mut first = None;
        for shape in given.features(self.ws, &self.known.picked)? {
            let id = self.ws.cx.doc.state.next_id;
            self.step(&Step::AddShape {
                name: given.name.clone(),
                shape: Box::new(shape),
            })?;
            first = first.or(Some(id));
        }
        Ok(first.map_or(Value::Nil, feature))
    }

    /// The functions that change nothing.
    fn read(&self, name: &str, a: &[Value]) -> Result<Value, String> {
        let ws = &*self.ws;
        match name {
            "rad" => map(vec![("rad", Value::Number(argument_number(a, 0, name)?))]),
            "feature" => model::named(ws, argument_text(a, 0, name)?, whole_or(a.get(1), 1)?),
            "made" => self.made(a),
            "object" => {
                let id = a.first().and_then(Value::as_whole);
                let id = id.and_then(|n| u64::try_from(n).ok());
                Ok(feature(id.ok_or("object needs the number of a feature")?))
            }
            "features" => model::features(ws, a.first().and_then(Value::as_text)),
            "selected" => model::selected(ws),
            "face" => face(a),
            "edge" => meet("Edge", a),
            "vertex" => meet("Vertex", a),
            "parameter" => model::parameter_value(ws, argument_text(a, 0, name)?),
            "parameters" => model::parameters(ws),
            "value" => {
                let name = argument_text(a, 0, name)?;
                let value = self.known.values.get(name).cloned();
                value.ok_or_else(|| format!("the dialog has no row {name}"))
            }
            "table" => {
                let name = argument_text(a, 0, name)?;
                let text = self.known.tables.get(name);
                crate::table::read(text.ok_or_else(|| format!("the plugin has no table {name}"))?)
            }
            // The rows of a list of the open dialog, the heads of its columns
            // first: texts as they are shown.
            "rows" => {
                let key = argument_text(a, 0, name)?;
                let heads = self.ws.list_columns(key);
                let all = std::iter::once(heads).chain(self.cells(key));
                let texts = |r: Vec<String>| Value::list(r.into_iter().map(Value::text).collect());
                Value::list(all.map(texts).collect::<Result<_, _>>()?)
            }
            // The value itself, not the text with the decimals of the options.
            "row" => {
                let key = argument_text(a, 0, name)?;
                let value = self.ws.field_now(key).ok_or_else(|| self.no_row(key))?;
                Ok(match value_of(&value)? {
                    Some(value) => value,
                    None => Value::text(ws.field_text(key)),
                })
            }
            "free_name" => model::free_name(ws, argument_text(a, 0, name)?),
            "shown" => Ok(Value::text(ws.field_text(argument_text(a, 0, name)?))),
            // A command this program has and lets a script run.
            "has_command" => {
                let id = argument_text(a, 0, name)?;
                let known = kangal_core::workbench::command_info(id).is_some();
                Ok(Value::Bool(known && may_run(id).is_ok()))
            }
            "measure" => model::measure(ws, argument_feature(a, 0, name)?),
            _ => Err(format!("there is no function {name}")),
        }
    }
}

impl Host for Bridge<'_> {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Reply, String> {
        if OWN.contains(&name) {
            return self.own(name, arguments);
        }
        self.table_step(name, arguments)?;
        Ok(Reply::Value(Value::Nil))
    }

    fn part(&mut self, of: Object, name: &str) -> Result<Value, String> {
        model::part(self.ws, of.id, name)
    }

    fn name(&self, of: Object) -> String {
        model::name(&*self.ws, of.id)
    }
}

/// The error says why command `id` is closed to macros.
fn may_run(id: &str) -> Result<(), String> {
    if id.starts_with(kangal_core::plugin_script::PREFIX) {
        return Err(format!("{id} is of a plugin: its steps go into a macro"));
    }
    if !kangal_core::runs_in_macro(id) {
        return Err(format!(
            "{id} is not for macros: it is about files, the window or the user's own settings, or nobody has opened it to them"
        ));
    }
    Ok(())
}

/// Is the last value of a call, a map in the place of value `key`, the rest
/// of the values by name, and not that value itself (a face, a change)?
fn is_rest(key: Option<&str>, value: &Value) -> bool {
    /// Values that are maps themselves.
    const MAPS: [&str; 6] = ["name", "at", "frame", "edit", "to", "target"];
    let Some(key) = key else {
        return true;
    };
    let has = |k: &str| value.as_map().is_some_and(|m| m.contains_key(k));
    // A name is a text, or a face, edge or vertex.
    let sub = ["Face", "Edge", "Vertex"].into_iter().any(has);
    has(key) || !MAPS.contains(&key) || (key == "name" && !sub)
}

fn argument_text<'v>(a: &'v [Value], i: usize, name: &str) -> Result<&'v str, String> {
    a.get(i)
        .and_then(Value::as_text)
        .ok_or_else(|| format!("{name}: value {} is a text", i + 1))
}

fn argument_number(a: &[Value], i: usize, name: &str) -> Result<f64, String> {
    a.get(i)
        .and_then(Value::as_number)
        .ok_or_else(|| format!("{name}: value {} is a number", i + 1))
}

fn argument_feature(a: &[Value], i: usize, name: &str) -> Result<u64, String> {
    match a.get(i) {
        Some(Value::Object(o)) if o.kind == FEATURE => Ok(o.id),
        _ => Err(format!("{name}: value {} is a feature", i + 1)),
    }
}

fn whole_or(value: Option<&Value>, other: usize) -> Result<usize, String> {
    match value {
        None => Ok(other),
        Some(v) => v
            .as_whole()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| "counts are whole numbers from 1".into()),
    }
}
