// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Check dialog (docs/design/design-table.md §6): a condition that
//! should hold, how to say that it does not, and whether it holds now.

use super::{change, text_rows};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::params::{CheckKind, ParamError, ParamId};

/// The check types, in `CheckKind::ALL` order.
const KINDS: &[&str] = &[
    "opt_check_silent",
    "opt_check_information",
    "opt_check_warning",
];

#[derive(Default)]
pub struct CheckCommand {
    /// The check being edited; `None` for a new one.
    selected: Option<ParamId>,
    name: String,
    kind: CheckKind,
    condition: String,
    note: String,
    filter: String,
    message: Option<ParamError>,
    // As of the last sync.
    checks: Vec<(ParamId, String)>,
    params: Vec<String>,
    /// The i18n key of the saved check's state.
    state: Option<&'static str>,
}

impl CheckCommand {
    pub fn new() -> CheckCommand {
        CheckCommand::default()
    }

    fn clear(&mut self) {
        self.selected = None;
        self.name.clear();
        self.condition.clear();
        self.note.clear();
        self.kind = CheckKind::default();
    }
}

impl Command for CheckCommand {
    fn id(&self) -> &'static str {
        "know_check"
    }

    fn prompt(&self) -> &'static str {
        "prompt_check"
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
        let mut rows = Vec::new();
        if !self.checks.is_empty() {
            rows.push(row(
                "f_check_list",
                FieldValue::List {
                    rows: self.checks.len(),
                    selected: self
                        .selected
                        .and_then(|id| self.checks.iter().position(|c| c.0 == id)),
                },
            ));
        }
        if self.selected.is_some() {
            rows.push(row("f_check_name", FieldValue::Edit));
        }
        rows.push(row(
            "f_check_kind",
            FieldValue::Choice {
                options: KINDS,
                selected: CheckKind::ALL
                    .iter()
                    .position(|k| *k == self.kind)
                    .unwrap_or(0),
            },
        ));
        rows.push(row("f_check_condition", FieldValue::Edit));
        rows.push(row("f_check_message", FieldValue::Edit));
        rows.push(row("f_fx_filter", FieldValue::Edit));
        rows.push(row(
            "f_know_params",
            FieldValue::List {
                rows: self.params.len(),
                selected: None,
            },
        ));
        if let Some(state) = self.state {
            rows.push(row("f_check_state", FieldValue::Info(state)));
        }
        if self.selected.is_some() {
            rows.push(row("f_check_new", FieldValue::Button { enabled: true }));
            rows.push(row("f_check_delete", FieldValue::Button { enabled: true }));
        }
        if self.message.is_some() {
            rows.push(row("f_know_message", FieldValue::Text));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_check_name" => self.name.clone(),
            "f_check_condition" => self.condition.clone(),
            "f_check_message" => self.note.clone(),
            "f_fx_filter" => self.filter.clone(),
            "f_know_message" => self
                .message
                .as_ref()
                .map(|m| m.text(lang))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_check_list" => text_rows(self.checks.iter().map(|c| &c.1)),
            "f_know_params" => text_rows(&self.params),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        self.message = None;
        match key {
            "f_check_list" => {
                let checks = &cx.doc.state.parameters.checks;
                if let Some(c) = row.and_then(|i| checks.get(i)) {
                    self.selected = Some(c.id);
                    self.name = c.name.clone();
                    self.kind = c.kind;
                    self.note = c.message.clone();
                    self.condition = cx.doc.knowledge_text(c.id);
                }
            }
            "f_know_params" => {
                if let Some(name) = row.and_then(|i| self.params.get(i)) {
                    if !self.condition.is_empty() && !self.condition.ends_with([' ', '(']) {
                        self.condition.push(' ');
                    }
                    self.condition.push_str(name);
                }
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let table = &cx.doc.state.parameters;
        self.checks = table
            .checks
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect();
        if !self.checks.iter().any(|c| Some(c.0) == self.selected) {
            self.selected = None;
        }
        self.state = self.selected.and_then(|id| {
            let result = cx.doc.check_results().into_iter().find(|r| r.0 == id)?.1;
            Some(match result {
                Ok(true) => "check_holds",
                Ok(false) => "check_violated",
                Err(_) => "check_broken",
            })
        });
        let filter = self.filter.trim().to_lowercase();
        self.params = cx
            .doc
            .param_rows_for(&self.filter)
            .into_iter()
            .filter(|p| filter.is_empty() || p.name.to_lowercase().contains(&filter))
            .map(|p| cx.doc.param_name(&p.target))
            .collect();
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_check_kind", FieldValue::Choice { selected, .. }) = (key, value) {
            if let Some(k) = CheckKind::ALL.get(selected) {
                self.kind = *k;
            }
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.message = None;
        match key {
            "f_check_name" => self.name = text.to_owned(),
            "f_check_condition" => self.condition = text.to_owned(),
            "f_check_message" => self.note = text.to_owned(),
            "f_fx_filter" => self.filter = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_check_delete" => {
                if let Some(id) = self.selected {
                    self.message = change(cx, |doc| doc.delete_param(id)).err();
                }
                self.clear();
            }
            "f_check_new" => self.clear(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.condition.trim().is_empty() && self.selected.is_none() {
            return Ok(Flow::Finish);
        }
        let (selected, kind) = (self.selected, self.kind);
        let (condition, note, name) =
            (self.condition.clone(), self.note.clone(), self.name.clone());
        let out = change(cx, |doc| {
            let id = doc.set_check(selected, kind, &condition, &note)?;
            if selected.is_some() {
                doc.rename_param(id, &name)?;
            }
            Ok(())
        });
        match out {
            Ok(()) => Ok(Flow::Finish),
            Err(e) => {
                self.message = Some(e);
                Err("err_knowledge")
            }
        }
    }
}
