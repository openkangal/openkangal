// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of parameters and formulas (docs/design/
//! parameters.md §4): the parameter operations every front end reports
//! (each one undo step, journalled), and formulas typed into the value rows
//! of a dialog: shown with an f(x) mark while the dialog is open, written as
//! relations on the feature's numbers at OK.

use crate::command::{Command, FieldValue};
use crate::doc::Document;
use crate::journal::{ParameterValue, Step};
use crate::params::expr::{self, Expr};
use crate::params::readers::Readers;
use crate::params::value::{truth_of, Held};
use crate::params::{fields, ParamError, ParamId, ParamKind, ParamRef, ParamRow};
use crate::session::Session;
use std::collections::BTreeMap;

/// The formulas of the open dialog's value rows, by row key.
#[derive(Clone, Debug, Default)]
pub(crate) struct FieldFormulas {
    rows: BTreeMap<&'static str, Expr>,
}

/// What a value typed by the user is: a plain value (mm, radians), the words
/// of a text or a choice, or a formula (it names a parameter).
#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    Value(f64),
    Words(String),
    Formula(Expr),
}

impl Typed {
    /// The value, the words and the formula as a journal keeps them.
    fn parts(&self, doc: &Document) -> (Option<f64>, Option<String>, Option<String>) {
        match self {
            Typed::Value(v) => (Some(*v), None, None),
            Typed::Words(w) => (None, Some(w.clone()), None),
            Typed::Formula(e) => (None, None, Some(e.print(&|r| doc.param_name(r)))),
        }
    }

    /// What a journal kept; `None`: nothing.
    fn from_parts(
        doc: &Document,
        value: Option<f64>,
        words: Option<&str>,
        formula: Option<&str>,
    ) -> Result<Option<Typed>, ParamError> {
        Ok(match (formula, words, value) {
            (Some(f), ..) => Some(Typed::Formula(doc.parse_formula(f)?)),
            (None, Some(w), _) => Some(Typed::Words(w.to_owned())),
            (None, None, v) => v.map(Typed::Value),
        })
    }

    fn put_into(&self, doc: &mut Document, target: &ParamRef) -> Result<(), ParamError> {
        match self {
            Typed::Value(v) => doc.set_param_value(target, *v),
            Typed::Words(w) => {
                let kind = doc.param_value(target).map(|p| p.1).unwrap_or_default();
                doc.set_param_held(target, &Held::of(kind, 0.0, w))
            }
            Typed::Formula(e) => doc.set_formula_expr(target, e).map(|_| ()),
        }
    }
}

impl Session {
    // ---- reading ----------------------------------------------------------------

    /// Every parameter: user parameters, then the numbers of every feature.
    pub fn param_rows(&self) -> Vec<ParamRow> {
        self.cx.doc.param_rows()
    }

    /// A parameter's value with its unit, in the display units.
    pub fn param_value_text(&self, kind: ParamKind, value: f64) -> String {
        self.number_format().param_text(kind, value)
    }

    /// What parameter `r` holds, as shown.
    pub fn held_text(&self, r: &ParamRef) -> String {
        match self.cx.doc.param_held(r) {
            Some((held, kind)) => self.number_format().held_text(kind, &held),
            None => String::new(),
        }
    }

    /// The parameter a name or path stands for.
    pub fn resolve_param(&self, name: &str) -> Option<ParamRef> {
        self.cx.doc.resolve_param(name)
    }

    /// The user parameter or relation called `name` (or `#id`).
    pub fn param_id(&self, name: &str) -> Option<ParamId> {
        let name = name.trim();
        let table = &self.cx.doc.state.parameters;
        if let Some(id) = name.strip_prefix('#').and_then(|n| n.parse().ok()) {
            let id = ParamId(id);
            return (table.user(id).is_some() || table.relation(id).is_some()).then_some(id);
        }
        table
            .user
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.id)
            .or_else(|| {
                table
                    .relations
                    .iter()
                    .find(|r| r.name == name)
                    .map(|r| r.id)
            })
    }

    /// Reads a value typed for a parameter of `kind`: a number in display
    /// units (also with a unit, or arithmetic on numbers), or a formula
    /// when it names a parameter. What is typed for a text or a choice is
    /// the words themselves, and a formula after `=`; for yes or no, one of
    /// those words or a formula.
    pub fn read_typed(&self, kind: ParamKind, text: &str) -> Result<Typed, ParamError> {
        if kind.is_words() {
            let text = text.trim();
            return Ok(match text.strip_prefix('=') {
                Some(formula) => Typed::Formula(self.cx.doc.parse_formula(formula)?),
                None => Typed::Words(text.to_owned()),
            });
        }
        if let Some(yes) = truth_of(text).filter(|_| kind == ParamKind::Truth) {
            return Ok(Typed::Value(f64::from(u8::from(yes))));
        }
        let plain = self.number_format().style.plain_numbers(text);
        let e = self.cx.doc.parse_formula(&plain)?;
        if e.refs().is_empty() {
            let bare = text.trim().strip_prefix('=').unwrap_or(text.trim());
            return Ok(Typed::Value(self.number_format().parse(kind, bare)?));
        }
        Ok(Typed::Formula(e))
    }

    /// Says how a number the user typed was read when it can mean two things
    /// (`1,234`).
    pub fn tell_typed(&mut self, text: &str) {
        if let Some(two) = self.number_format().style.two_ways(text) {
            self.status_text = Some(two.text(self.lang));
        }
    }

    // ---- changing -----------------------------------------------------------------

    /// Runs `change` on a copy of the document; when it succeeds and changed
    /// something, the copy becomes the document in one undo step. A refused
    /// change leaves nothing behind.
    fn param_change<T>(
        &mut self,
        change: impl FnOnce(&mut Document) -> Result<T, ParamError>,
    ) -> Result<T, ParamError> {
        if let Some(why) = self.cx.read_only {
            return Err(ParamError::Refused(why, String::new()));
        }
        let mut trial = self.cx.doc.without_history();
        let out = change(&mut trial)?;
        if trial.state != self.cx.doc.state {
            self.cx.doc.checkpoint();
            self.cx.doc.state = trial.state;
        }
        self.refresh_after_params();
        Ok(out)
    }

    fn refresh_after_params(&mut self) {
        self.error = None;
        // A dialog open on a feature shows its numbers as they are now.
        self.refresh();
    }

    /// Adds a user parameter of `kind`, named `name` (`Length.1`, ... when
    /// `None`), with the value or formula `text` (none: 0). One undo step.
    pub fn add_parameter(
        &mut self,
        kind: ParamKind,
        name: Option<&str>,
        text: Option<&str>,
    ) -> Result<ParamId, ParamError> {
        self.add_parameter_of(kind, name, text, &[])
    }

    /// [`Self::add_parameter`]; `choices`: the list of a choice, which is the
    /// first of them when no text says otherwise.
    pub fn add_parameter_of(
        &mut self,
        kind: ParamKind,
        name: Option<&str>,
        text: Option<&str>,
        choices: &[String],
    ) -> Result<ParamId, ParamError> {
        let typed = match text.map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => self.read_typed(kind, t)?,
            None => Typed::Value(0.0),
        };
        let id = self.add_parameter_typed(kind, name, typed, choices)?;
        self.tell_typed(text.unwrap_or_default());
        Ok(id)
    }

    /// [`Self::add_parameter`] with a value in stored units (mm, radians).
    pub fn add_parameter_value(
        &mut self,
        kind: ParamKind,
        name: Option<&str>,
        value: f64,
    ) -> Result<ParamId, ParamError> {
        self.add_parameter_typed(kind, name, Typed::Value(value), &[])
    }

    fn add_parameter_typed(
        &mut self,
        kind: ParamKind,
        name: Option<&str>,
        typed: Typed,
        choices: &[String],
    ) -> Result<ParamId, ParamError> {
        let (value, text, formula) = typed.parts(&self.cx.doc);
        let value = value.unwrap_or(0.0);
        let rec = self.rec(|_| {
            Some(Step::AddParameter {
                kind,
                name: name.map(str::to_owned),
                value,
                formula,
                text,
                choices: choices.to_vec(),
            })
        });
        let out = self.param_change(|doc| {
            let id = doc.add_user_param(kind, name, value)?;
            if !choices.is_empty() {
                doc.set_param_options(id, choices.to_vec())?;
            }
            if !matches!(typed, Typed::Value(_)) {
                typed.put_into(doc, &ParamRef::User(id))?;
            }
            Ok(id)
        });
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// Gives a parameter the value or formula `text` as the user typed it
    /// (display units; a name makes it a formula). One undo step.
    pub fn set_parameter(&mut self, target: &ParamRef, text: &str) -> Result<(), ParamError> {
        let (_, kind) = self
            .cx
            .doc
            .param_value(target)
            .ok_or_else(|| ParamError::Unknown(self.cx.doc.param_label(target)))?;
        match self.read_typed(kind, text)? {
            Typed::Value(v) => self.set_parameter_value(target, v)?,
            Typed::Words(w) => self.set_parameter_words(target, &w)?,
            Typed::Formula(e) => self.set_formula_expr(target, &e).map(|_| ())?,
        }
        self.tell_typed(text);
        Ok(())
    }

    /// Gives a parameter a plain value (mm, radians, the number); refused
    /// while a formula drives it. One undo step.
    pub fn set_parameter_value(&mut self, target: &ParamRef, value: f64) -> Result<(), ParamError> {
        let rec = self.rec(|_| {
            Some(Step::SetParameter {
                target: target.clone(),
                value: Some(value),
                formula: None,
                text: None,
            })
        });
        let out = self.param_change(|doc| doc.set_param_value(target, value));
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// Gives a text or a choice its words. One undo step.
    pub fn set_parameter_words(
        &mut self,
        target: &ParamRef,
        words: &str,
    ) -> Result<(), ParamError> {
        let rec = self.rec(|_| {
            Some(Step::SetParameter {
                target: target.clone(),
                value: None,
                formula: None,
                text: Some(words.to_owned()),
            })
        });
        let typed = Typed::Words(words.to_owned());
        let out = self.param_change(|doc| typed.put_into(doc, target));
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// Gives several parameters their values or formulas at once: one undo
    /// step and one update. All are tried first, in this order; when one is
    /// refused nothing changes, and every refused one is told with its reason.
    pub fn set_parameters(
        &mut self,
        values: &[(ParamRef, Typed)],
    ) -> Result<(), Vec<(ParamRef, ParamError)>> {
        let mut trial = self.cx.doc.without_history();
        let mut refused = Vec::new();
        for (target, typed) in values {
            let done = typed.put_into(&mut trial, target);
            refused.extend(done.err().map(|e| (target.clone(), e)));
        }
        if !refused.is_empty() {
            return Err(refused);
        }
        let Some((first, _)) = values.first() else {
            return Ok(());
        };
        let rec = self.rec(|s| {
            let step = |(target, typed): &(ParamRef, Typed)| {
                let (value, text, formula) = typed.parts(&s.cx.doc);
                ParameterValue {
                    target: target.clone(),
                    value,
                    formula,
                    text,
                }
            };
            let values = values.iter().map(step).collect();
            Some(Step::SetParameters { values })
        });
        let out = self.param_change(|doc| {
            doc.state = trial.state;
            Ok(())
        });
        out.map_err(|e| {
            rec.discard();
            vec![(first.clone(), e)]
        })
    }

    /// Drives a parameter with a formula (names as the user types them).
    /// One undo step; refused with the reason.
    pub fn set_formula(&mut self, target: &ParamRef, text: &str) -> Result<ParamId, ParamError> {
        let plain = self.number_format().style.plain_numbers(text);
        let e = self.cx.doc.parse_formula(&plain)?;
        let id = self.set_formula_expr(target, &e)?;
        self.tell_typed(text);
        Ok(id)
    }

    fn set_formula_expr(&mut self, target: &ParamRef, e: &Expr) -> Result<ParamId, ParamError> {
        let display = e.print(&|r| self.cx.doc.param_name(r));
        let rec = self.rec(|_| {
            Some(Step::SetParameter {
                target: target.clone(),
                value: None,
                formula: Some(display.clone()),
                text: None,
            })
        });
        let out = self.param_change(|doc| doc.set_formula_expr(target, e));
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// Removes the formula of a parameter (its value stays). Whether it had
    /// one. One undo step.
    pub fn remove_formula(&mut self, target: &ParamRef) -> bool {
        if self.cx.doc.state.parameters.relation_of(target).is_none() {
            return false;
        }
        let _rec = self.rec(|_| {
            Some(Step::RemoveFormula {
                target: target.clone(),
            })
        });
        self.param_change(|doc| Ok(doc.remove_formula(target)))
            .unwrap_or(false)
    }

    /// Renames a user parameter or a relation; the formulas that use it keep
    /// working. One undo step.
    pub fn rename_parameter(&mut self, id: ParamId, name: &str) -> Result<(), ParamError> {
        let rec = self.rec(|_| {
            Some(Step::RenameParameter {
                id,
                name: name.to_owned(),
            })
        });
        let out = self.param_change(|doc| doc.rename_param(id, name));
        if out.is_err() {
            rec.discard();
        }
        out
    }

    /// What the formulas that read parameter `id` drive, by name.
    fn names_of_readers(&self, id: ParamId) -> Vec<String> {
        let table = &self.cx.doc.state.parameters;
        let readers = table.readers_of(&ParamRef::User(id));
        let read = table.relations.iter().filter(|r| readers.contains(&r.id));
        read.map(|r| self.cx.doc.param_name(&r.target)).collect()
    }

    /// Deletes a user parameter nothing reads, with the formula that drives
    /// it, or a relation. One undo step. One that is read is refused with its
    /// readers: [`Self::delete_parameter_with`] says what becomes of them.
    pub fn delete_parameter(&mut self, id: ParamId) -> Result<(), ParamError> {
        let r = ParamRef::User(id);
        let read = self.cx.doc.readers_shown(&r).into_iter();
        let readers: Vec<String> = read.map(|x| x.text).collect();
        if !readers.is_empty() {
            return Err(ParamError::Used(self.cx.doc.param_label(&r), readers));
        }
        self.delete_parameter_with(id, Readers::default())
    }

    /// Delete in the tree: a parameter that others read opens the Formula
    /// dialog with the question what becomes of them.
    pub fn ask_delete_parameter(&mut self, id: ParamId) -> Result<(), ParamError> {
        match self.delete_parameter(id) {
            Err(ParamError::Used(..)) if self.edit_parameter(&ParamRef::User(id)) => {
                self.press("f_fx_delete");
                Ok(())
            }
            other => other,
        }
    }

    /// Deletes a user parameter with the formula that drives it; what reads
    /// it holds its last value instead or is deleted too. One undo step.
    pub fn delete_parameter_with(&mut self, id: ParamId, how: Readers) -> Result<(), ParamError> {
        let rec = self.rec(|_| {
            Some(Step::DeleteParameter {
                id,
                readers: Some(how),
            })
        });
        let readers = self.names_of_readers(id);
        let out = self.param_change(|doc| doc.delete_param_as(id, how));
        match &out {
            Ok(()) if !readers.is_empty() => {
                let key = match how {
                    Readers::KeepValue => "note_readers_kept",
                    Readers::Delete => "note_readers_gone",
                };
                self.cx.note = Some((key, readers.join(", ")));
                self.take_note();
            }
            Ok(()) => {}
            Err(_) => rec.discard(),
        }
        out
    }

    /// Opens the Formula dialog with `target` selected (a parameter or a
    /// relation double-clicked in the tree). Returns whether it opened.
    pub fn edit_parameter(&mut self, target: &ParamRef) -> bool {
        if !self.run("formula") {
            return false;
        }
        let mut rows = self.param_rows();
        if self.cx.doc.is_switch(target) {
            // Whether features are there is listed only when asked for.
            let asked = "\\active";
            let _ = self.set_field_text("f_fx_filter", asked);
            rows.extend(self.cx.doc.switch_rows());
            let mut seen: Vec<ParamRef> = Vec::new();
            rows.retain(|r| {
                let new = !seen.contains(&r.target);
                seen.push(r.target.clone());
                new && r.name.to_lowercase().contains(asked)
            });
        }
        let at = rows.iter().position(|r| &r.target == target);
        if let (Some(i), Some(FieldValue::List { rows, .. })) = (at, self.dialog_value("f_fx_list"))
        {
            self.set_field(
                "f_fx_list",
                FieldValue::List {
                    rows,
                    selected: Some(i),
                },
            );
        }
        true
    }

    fn dialog_value(&self, key: &str) -> Option<FieldValue> {
        self.dialog()?
            .into_iter()
            .find(|f| f.key == key)
            .map(|f| f.value)
    }

    // ---- formulas in dialog rows ------------------------------------------------------

    /// The parameter the value row `key` of the open dialog edits: the
    /// command's own (a dimension), or the number of the feature being
    /// redefined that the row edits.
    fn row_target(&self, key: &str) -> Option<ParamRef> {
        let cmd = self.active_command()?;
        if let Some(t) = cmd.param_target(key) {
            return Some(t);
        }
        let f = self.cx.doc.feature(cmd.editing()?)?;
        if matches!(f.kind, crate::doc::FeatureKind::Sketch(_)) {
            return None;
        }
        Some(ParamRef::feature(f.id, fields::path_of_key(&f.kind, key)?))
    }

    /// The formula of the value row `key` of the open dialog, as shown
    /// (names): the row shows its value with an f(x) mark and is not
    /// edited by dragging until the formula is removed.
    pub fn field_formula(&self, key: &str) -> Option<String> {
        self.field_formulas
            .rows
            .get(key)
            .map(|e| e.print(&|r| self.cx.doc.param_name(r)))
    }

    /// Can the value row `key` of the open dialog carry a formula that
    /// drives a parameter (a number of a feature, a sketch dimension, the
    /// Formula dialog's value)? Front ends show the f(x) button on those
    /// rows; any value row still takes a formula typed into it (evaluated
    /// once where nothing can be driven).
    pub fn field_takes_formula(&self, key: &str) -> bool {
        let Some(cmd) = self.active_command() else {
            return false;
        };
        let on_dialog = self
            .dialog()
            .is_some_and(|rows| rows.iter().any(|f| f.key == key));
        on_dialog
            && cmd.formula_row(key).unwrap_or_else(|| {
                self.row_target(key).is_some() || fields::PARAM_KEYS.contains(&key)
            })
    }

    /// Is the value row `key` driven by a formula?
    pub fn field_is_driven(&self, key: &str) -> bool {
        self.field_formulas.rows.contains_key(key)
    }

    /// The user typed `text` into the value row `key` of the open dialog
    /// or the tool's settings window: a formula when it names a parameter
    /// (`=H*2`, `H + 5mm`), else a value in display units (`2 in`). The
    /// row takes the value now. A formula on a dialog row stays with it
    /// (the f(x) mark) and becomes a relation on the feature's number at
    /// OK; one on a settings row only gives its value. Empty text removes
    /// the row's formula. Refused with the reason.
    pub fn set_field_formula(&mut self, key: &str, text: &str) -> Result<(), ParamError> {
        let rec = self.rec(|s| {
            (s.active_id().is_some() && !s.journal_quiet()).then(|| Step::Set {
                key: key.to_owned(),
                value: crate::journal::Val::Formula {
                    // As it reads in every setting: a macro has the point,
                    // so that it does the same on every computer.
                    text: s.number_format().style.plain_numbers(text).into_owned(),
                },
            })
        });
        let out = self.set_field_formula_inner(key, text);
        match out {
            Ok(()) => self.tell_typed(text),
            Err(_) => rec.discard(),
        }
        out
    }

    fn set_field_formula_inner(&mut self, key: &str, text: &str) -> Result<(), ParamError> {
        let unknown = || ParamError::Unknown(key.to_owned());
        // A command that writes the formula itself (the Formula dialog).
        if let Some(result) = self
            .with_command(|cmd, cx| cmd.set_formula_in(cx, key, text))
            .flatten()
        {
            self.refresh();
            return result;
        }
        let dialog_row = self
            .dialog()
            .and_then(|rows| rows.into_iter().find(|f| f.key == key));
        let (field, on_dialog) = match dialog_row {
            Some(f) => (f, true),
            None => (
                self.tool_settings()
                    .and_then(|t| t.field(key).copied())
                    .ok_or_else(unknown)?,
                false,
            ),
        };
        let kind = ParamKind::of_field(&field.value).ok_or_else(unknown)?;
        if text.trim().is_empty() {
            self.field_formulas.rows.remove(field.key);
            self.refresh();
            return Ok(());
        }
        // A force or a pressure: no parameter of a part is one, so what is
        // typed is a value.
        let quantity = self.field_quantity(&field).unwrap_or(kind.quantity());
        if quantity != kind.quantity() {
            let v = self.number_format().parse_quantity(quantity, text)?;
            self.set_field_unlocked(field.key, FieldValue::Number(v));
            return Ok(());
        }
        let value = match self.read_typed(kind, text)? {
            Typed::Value(v) => {
                self.field_formulas.rows.remove(field.key);
                v
            }
            // No row of a dialog is a text that a formula drives.
            Typed::Words(_) => return Err(unknown()),
            Typed::Formula(e) => {
                let v = match self.row_target(field.key) {
                    Some(target) => self.cx.doc.try_formula(&target, &e)?,
                    None => {
                        let doc = &self.cx.doc;
                        let value = |r: &ParamRef| doc.known_value(r);
                        let q = expr::eval(&e, &value, expr::BareUnits::FORMULA)?;
                        expr::assign(q, kind, expr::BareUnits::FORMULA)?
                    }
                };
                if on_dialog {
                    self.field_formulas.rows.insert(field.key, e);
                }
                v
            }
        };
        let value = ParamKind::field_value(value, &field.value).ok_or_else(unknown)?;
        self.set_field_unlocked(field.key, value);
        Ok(())
    }

    /// Removes the formula of the value row `key` (the value stays).
    pub fn clear_field_formula(&mut self, key: &str) {
        if self.field_is_driven(key) {
            let _ = self.set_field_formula(key, "");
        }
    }

    /// A new command became the active one: its value rows show the
    /// formulas that drive what they edit.
    pub(crate) fn begin_field_formulas(&mut self) {
        self.field_formulas.rows.clear();
        let Some(cmd) = self.active_command() else {
            return;
        };
        let doc = &self.cx.doc;
        let table = &doc.state.parameters;
        let mut found: Vec<(&'static str, String)> = Vec::new();
        if let Some(f) = cmd
            .editing()
            .and_then(|id| doc.feature(id))
            .filter(|f| !matches!(f.kind, crate::doc::FeatureKind::Sketch(_)))
        {
            // Only the parameter each row edits (a shell's Other
            // thickness row: the last face picked, not every face).
            for p in fields::params(&f.kind)
                .into_iter()
                .filter(|p| fields::path_of_key(&f.kind, p.key).as_deref() == Some(&*p.path))
            {
                if let Some(rel) = table.relation_of(&ParamRef::feature(f.id, p.path)) {
                    found.push((p.key, rel.formula.clone()));
                }
            }
        }
        for field in cmd.fields() {
            if let Some(rel) = cmd
                .param_target(field.key)
                .and_then(|t| table.relation_of(&t))
            {
                found.push((field.key, rel.formula.clone()));
            }
        }
        for (key, stored) in found {
            if let Ok(e) = expr::parse(&stored, &|_| None) {
                self.field_formulas.rows.insert(key, e);
            }
        }
    }

    /// The dialog was closed without OK.
    pub(crate) fn end_field_formulas(&mut self) {
        self.field_formulas.rows.clear();
    }

    /// OK of `cmd` finished it: its rows' formulas become relations on the
    /// numbers they edit (the feature it wrote or redefined, its own
    /// targets), in the same undo step; a row whose formula was removed
    /// leaves its number plain.
    pub(crate) fn commit_field_formulas(&mut self, cmd: &dyn Command) {
        let rows = std::mem::take(&mut self.field_formulas.rows);
        let mut targets: Vec<(&'static str, ParamRef)> = cmd
            .fields()
            .iter()
            .filter_map(|f| cmd.param_target(f.key).map(|t| (f.key, t)))
            .collect();
        if let Some(f) = self
            .cx
            .committed
            .or(cmd.editing())
            .and_then(|id| self.cx.doc.feature(id))
            .filter(|f| !matches!(f.kind, crate::doc::FeatureKind::Sketch(_)))
        {
            // Only the parameter each row edits (a shell's Other
            // thickness row: the last face picked, not every face).
            for p in fields::params(&f.kind)
                .into_iter()
                .filter(|p| fields::path_of_key(&f.kind, p.key).as_deref() == Some(&*p.path))
            {
                targets.push((p.key, ParamRef::feature(f.id, p.path)));
            }
        }
        for (key, target) in targets {
            match rows.get(key) {
                Some(e) => {
                    // A formula that no longer fits (it would read itself
                    // through the redefined feature) leaves the value.
                    let _ = self.cx.doc.set_formula_expr(&target, e);
                }
                None => {
                    self.cx.doc.remove_formula(&target);
                }
            }
        }
    }

    /// Replays a parameter step of a journal.
    pub(crate) fn apply_param_step(&mut self, step: &Step) -> Result<(), String> {
        let lang = self.lang;
        let text = |e: ParamError| e.text(lang);
        match step {
            Step::AddParameter {
                kind,
                name,
                value,
                formula,
                text: words,
                choices,
            } => {
                let (words, formula) = (words.as_deref(), formula.as_deref());
                let typed = Typed::from_parts(&self.cx.doc, Some(*value), words, formula);
                let typed = typed.map_err(text)?.unwrap_or(Typed::Value(*value));
                self.add_parameter_typed(*kind, name.as_deref(), typed, choices)
                    .map_err(text)?;
            }
            Step::SetParameter {
                target,
                value,
                formula,
                text: words,
            } => match (value, formula, words) {
                (_, Some(f), _) => self.set_formula(target, f).map(|_| ()).map_err(text)?,
                (_, None, Some(w)) => self.set_parameter_words(target, w).map_err(text)?,
                (Some(v), None, None) => self.set_parameter_value(target, *v).map_err(text)?,
                (None, None, None) => {}
            },
            Step::SetParameters { values } => {
                let mut typed = Vec::new();
                for v in values {
                    let (words, formula) = (v.text.as_deref(), v.formula.as_deref());
                    let one = Typed::from_parts(&self.cx.doc, v.value, words, formula);
                    if let Some(one) = one.map_err(text)? {
                        typed.push((v.target.clone(), one));
                    }
                }
                let first = |e: Vec<(ParamRef, ParamError)>| e.into_iter().next();
                if let Err(e) = self.set_parameters(&typed) {
                    return Err(first(e).map_or_else(String::new, |e| e.1.text(lang)));
                }
            }
            Step::RemoveFormula { target } => {
                self.remove_formula(target);
            }
            Step::RenameParameter { id, name } => self.rename_parameter(*id, name).map_err(text)?,
            Step::DeleteParameter { id, readers } => {
                let how = readers.unwrap_or(Readers::Delete);
                self.delete_parameter_with(*id, how).map_err(text)?;
            }
            _ => {}
        }
        Ok(())
    }
}
