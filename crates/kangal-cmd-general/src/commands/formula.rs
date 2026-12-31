// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Formula dialog (f(x), Formulas; docs/design/parameters.md
//! §7): the parameters of the part with a name filter and a type filter,
//! a new user parameter of a chosen kind, and for the selected parameter
//! its name, its value and its formula.
//!
//! Each change goes into the document at once as its own undo step (OK and
//! Cancel both close the dialog): the rows that change a value are the same
//! session operations MCP and the journal use, through `cx.doc`.

use super::knowledge;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::params::{ParamError, ParamKind, ParamRef, ParamRow};

/// The type filter, in order (i18n keys).
const SHOW: &[&str] = &[
    "fx_show_all",
    "fx_show_user",
    "fx_show_driven",
    "pk_length",
    "pk_angle",
    "pk_real",
    "pk_integer",
    "pk_truth",
    "pk_text",
    "pk_choice",
    "pk_area",
    "pk_volume",
    "pk_mass",
    "pk_force",
];

/// The kinds of a new parameter, in `ParamKind::ALL` order.
const KINDS: &[&str] = &[
    "pk_length",
    "pk_angle",
    "pk_real",
    "pk_integer",
    "pk_truth",
    "pk_text",
    "pk_choice",
    "pk_area",
    "pk_volume",
    "pk_mass",
    "pk_force",
];

#[path = "formula_delete.rs"]
mod delete;
#[path = "formula_details.rs"]
mod details;

pub struct FormulaCommand {
    /// Only parameters whose name contains it (any case).
    filter: String,
    /// The index in [`SHOW`].
    show: usize,
    selected: Option<ParamRef>,
    /// The selected parameter has a formula of its own (not a table's or a
    /// rule's).
    has_formula: bool,
    /// Nothing can set it (what a measure reads, what a graph gives).
    read_only: bool,
    /// The index in [`KINDS`] of the next new parameter.
    new_kind: usize,
    /// Why the last change was refused.
    message: Option<ParamError>,
    /// Every parameter as of the last sync, and those the filters show.
    all: Vec<ParamRow>,
    shown: Vec<usize>,
    /// The texts of the list rows and of the selected parameter's value,
    /// in the display units of the last sync.
    texts: Vec<String>,
    value_text: String,
    /// The refinements of the selected parameter (More).
    details: details::Details,
    /// Asked before a parameter that others read is deleted.
    question: Option<delete::Question>,
}

impl FormulaCommand {
    pub fn new() -> FormulaCommand {
        FormulaCommand {
            filter: String::new(),
            show: 0,
            selected: None,
            has_formula: false,
            read_only: false,
            new_kind: 0,
            message: None,
            all: Vec::new(),
            shown: Vec::new(),
            texts: Vec::new(),
            value_text: String::new(),
            details: Default::default(),
            question: None,
        }
    }

    /// The dialog with `target` selected (a parameter double-clicked in
    /// the tree).
    pub fn on(target: ParamRef) -> FormulaCommand {
        FormulaCommand {
            selected: Some(target),
            ..FormulaCommand::new()
        }
    }

    fn passes(&self, row: &ParamRow) -> bool {
        let name = self.filter.trim().to_lowercase();
        let shown_kind = match SHOW.get(self.show).copied() {
            Some("fx_show_user") => row.user,
            Some("fx_show_driven") => row.relation.is_some(),
            Some(key) => ParamKind::ALL
                .iter()
                .find(|k| k.key() == key)
                .is_none_or(|k| *k == row.kind),
            None => true,
        };
        shown_kind && (name.is_empty() || row.name.to_lowercase().contains(&name))
    }

    fn selected_row(&self) -> Option<&ParamRow> {
        let target = self.selected.as_ref()?;
        self.all.iter().find(|r| &r.target == target)
    }

    /// [`knowledge::change`], a refusal said in the message row.
    fn change(
        &mut self,
        cx: &mut Cx,
        f: impl FnOnce(&mut crate::doc::Document) -> Result<(), ParamError>,
    ) {
        self.message = knowledge::change(cx, f).err();
    }
}

impl Default for FormulaCommand {
    fn default() -> Self {
        Self::new()
    }
}

impl Command for FormulaCommand {
    fn id(&self) -> &'static str {
        "formula"
    }

    fn prompt(&self) -> &'static str {
        "prompt_formula"
    }

    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![
            row("f_fx_filter", FieldValue::Edit),
            row(
                "f_fx_show",
                FieldValue::Choice {
                    options: SHOW,
                    selected: self.show,
                },
            ),
            row(
                "f_fx_list",
                FieldValue::List {
                    rows: self.shown.len(),
                    selected: self
                        .selected
                        .as_ref()
                        .and_then(|t| self.shown.iter().position(|&i| &self.all[i].target == t)),
                },
            ),
        ];
        if let Some(p) = self.selected_row() {
            rows.push(row(
                "f_fx_name",
                if p.user {
                    FieldValue::Edit
                } else {
                    FieldValue::Text
                },
            ));
            rows.push(row(
                "f_fx_value",
                // Driven: the formula's value, not edited here; nor is a
                // choice, which is made in the list, or what a measure reads.
                match p.relation.is_some() || p.kind == ParamKind::Choice || self.read_only {
                    true => FieldValue::Text,
                    false => p.kind.row(p.value),
                },
            ));
            rows.extend(self.details.choice_row());
            rows.extend(self.details.options_row());
            rows.push(row("f_fx_formula", FieldValue::Edit));
            rows.push(row(
                "f_fx_remove",
                FieldValue::Button {
                    enabled: self.has_formula,
                },
            ));
            rows.push(row("f_fx_delete", FieldValue::Button { enabled: p.user }));
            rows.extend(self.question.iter().flat_map(delete::Question::rows));
        }
        rows.push(row(
            "f_fx_new_kind",
            FieldValue::Choice {
                options: KINDS,
                selected: self.new_kind,
            },
        ));
        rows.push(row("f_fx_new", FieldValue::Button { enabled: true }));
        if self.message.is_some() {
            rows.push(row("f_fx_message", FieldValue::Text));
        }
        rows.extend(self.details.rows());
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let p = self.selected_row();
        match key {
            "f_fx_filter" => self.filter.clone(),
            "f_fx_name" => p.map(|p| p.name.clone()).unwrap_or_default(),
            // A text as it can be edited, without the mark of a formula.
            "f_fx_value" => match p.filter(|p| p.kind.is_words() && p.relation.is_none()) {
                Some(p) => p.text.clone(),
                None => self.value_text.clone(),
            },
            "f_fx_formula" => p
                .and_then(|p| p.relation.as_ref())
                .map(|r| r.1.clone())
                .unwrap_or_default(),
            "f_fx_message" => self
                .message
                .as_ref()
                .map(|m| m.text(lang))
                .unwrap_or_default(),
            _ => self.details.text(key).unwrap_or_default(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == details::CHOICE {
            return self.details.list();
        }
        if let Some(rows) = self.question.as_ref().and_then(|q| q.list(key)) {
            return rows;
        }
        if key != "f_fx_list" {
            return Vec::new();
        }
        self.shown
            .iter()
            .map(|&i| ListRow {
                key: "",
                items: Vec::new(),
                text: self.texts.get(i).cloned(),
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == details::CHOICE {
            return self.choose_value(cx, row);
        }
        if key == "f_fx_list" {
            self.selected = row
                .and_then(|r| self.shown.get(r))
                .map(|&i| self.all[i].target.clone());
            self.message = None;
            self.question = None;
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let f = cx.options.number_format();
        self.all = cx.doc.param_rows();
        // Whether each feature is there: a long list, for who asks for it.
        let asked = !self.filter.trim().is_empty() || SHOW.get(self.show) == Some(&"pk_truth");
        let chosen = (self.selected.as_ref()).is_some_and(|r| cx.doc.is_switch(r));
        let switches = match asked || chosen {
            true => cx.doc.switch_rows(),
            false => Vec::new(),
        };
        for row in switches {
            let wanted = asked || self.selected.as_ref() == Some(&row.target);
            if wanted && self.all.iter().all(|r| r.target != row.target) {
                self.all.push(row);
            }
        }
        self.shown = (0..self.all.len())
            .filter(|&i| self.passes(&self.all[i]))
            .collect();
        self.texts = self
            .all
            .iter()
            .map(|p| {
                let value = f.row_text(p);
                let folder = match &p.target {
                    ParamRef::User(id) => cx.doc.state.parameters.user(*id),
                    ParamRef::Feature { .. } => None,
                };
                let folder = folder.filter(|own| !own.folder.is_empty());
                let folder = folder.map_or_else(String::new, |own| format!("{} / ", own.folder));
                match &p.relation {
                    Some((_, formula)) => format!("{folder}{}    {value}    = {formula}", p.name),
                    None => format!("{folder}{}    {value}", p.name),
                }
            })
            .collect();
        if self.selected_row().is_none() {
            self.selected = None;
        }
        self.details = details::Details::read(cx, self.selected.as_ref());
        let selected = self.selected.as_ref();
        self.read_only = selected.is_some_and(|t| cx.doc.read_only_param(t));
        self.sync_question(cx);
        self.has_formula = self
            .selected
            .as_ref()
            .is_some_and(|t| cx.doc.state.parameters.relation_of(t).is_some());
        self.value_text = self
            .selected_row()
            .map(|p| match p.relation.is_some() {
                true => format!("{}  f(x)", f.row_text(p)),
                false => f.row_text(p),
            })
            .unwrap_or_default();
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_fx_show", FieldValue::Choice { selected, .. }) if selected < SHOW.len() => {
                self.show = selected
            }
            ("f_fx_new_kind", FieldValue::Choice { selected, .. }) if selected < KINDS.len() => {
                self.new_kind = selected
            }
            (key, FieldValue::Choice { selected, .. }) => {
                if let Some(q) = &mut self.question {
                    q.set(key, selected);
                }
            }
            _ => {}
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        let v = match value {
            FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => v,
            FieldValue::Integer { value, .. } => value as f64,
            FieldValue::Bool(on) if key == "f_fx_value" => f64::from(u8::from(on)),
            FieldValue::Bool(on) => return self.set_active(cx, key, on),
            other => return self.set_field(key, other),
        };
        if key == "f_fx_value" {
            if let Some(target) = self.selected.clone() {
                self.change(cx, |doc| doc.set_param_value(&target, v));
            }
        }
    }

    fn field_quantity(&self, key: &str) -> Option<crate::units::Quantity> {
        let own = self.selected_row().filter(|_| key == "f_fx_value");
        own.and_then(|p| p.kind.told_quantity())
    }

    fn formula_row(&self, key: &str) -> Option<bool> {
        (key == "f_fx_value").then_some(true)
    }

    /// A formula typed into the Value row drives the selected parameter at
    /// once, as the Formula row does.
    fn set_formula_in(
        &mut self,
        cx: &mut Cx,
        key: &str,
        text: &str,
    ) -> Option<Result<(), ParamError>> {
        if key != "f_fx_value" {
            return None;
        }
        let target = self.selected.clone()?;
        let mut result = Ok(());
        let text = text.trim();
        if text.is_empty() {
            self.change(cx, |doc| {
                doc.remove_formula(&target);
                Ok(())
            });
            return Some(Ok(()));
        }
        if let Some(result) = self.type_words(cx, &target, text) {
            return Some(result);
        }
        let plain = cx.options.number_format().style.plain_numbers(text);
        let typed = match cx.doc.parse_formula(&plain) {
            Ok(e) if e.refs().is_empty() => {
                let (now, kind) = cx.doc.param_value(&target).unwrap_or_default();
                let bare = text.strip_prefix('=').unwrap_or(text);
                cx.options
                    .number_format()
                    .parse_over(kind, bare, now)
                    .map(|v| (Some(v), None))
                    .map_err(ParamError::from)
            }
            Ok(e) => Ok((None, Some(e))),
            Err(e) => Err(ParamError::from(e)),
        };
        match typed {
            Ok((Some(v), _)) => self.change(cx, |doc| doc.set_param_value(&target, v)),
            Ok((None, Some(e))) => {
                self.change(cx, |doc| doc.set_formula_expr(&target, &e).map(|_| ()))
            }
            Ok((None, None)) => {}
            Err(e) => {
                self.message = Some(e.clone());
                result = Err(e);
            }
        }
        if let Some(e) = &self.message {
            result = Err(e.clone());
        }
        Some(result)
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if self.set_detail(cx, key, text) {
            return Ok(());
        }
        match key {
            "f_fx_filter" => self.filter = text.to_owned(),
            "f_fx_value" => {
                if let Some(target) = self.selected.clone() {
                    let _ = self.type_words(cx, &target, text);
                }
            }
            "f_fx_name" => {
                if let Some(ParamRef::User(id)) = self.selected.clone() {
                    self.change(cx, |doc| doc.rename_param(id, text));
                }
            }
            "f_fx_formula" => {
                if let Some(target) = self.selected.clone() {
                    if text.trim().is_empty() {
                        self.change(cx, |doc| {
                            doc.remove_formula(&target);
                            Ok(())
                        });
                    } else {
                        self.change(cx, |doc| doc.set_formula(&target, text).map(|_| ()));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_fx_new" => {
                let kind = ParamKind::ALL[self.new_kind.min(ParamKind::ALL.len() - 1)];
                let mut made = None;
                self.change(cx, |doc| {
                    made = Some(doc.add_user_param(kind, None, 0.0)?);
                    Ok(())
                });
                if let Some(id) = made {
                    self.selected = Some(ParamRef::User(id));
                    // The new parameter is shown whatever the filters were.
                    self.filter.clear();
                    self.show = 0;
                }
            }
            "f_fx_delete" => {
                self.delete_selected(cx);
            }
            "f_fx_remove" => {
                if let Some(target) = self.selected.clone() {
                    self.change(cx, |doc| {
                        doc.remove_formula(&target);
                        Ok(())
                    });
                }
            }
            _ if self.answer(cx, key) => {}
            _ => self.press_detail(cx, key),
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
