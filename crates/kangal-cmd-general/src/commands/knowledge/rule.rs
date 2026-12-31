// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Rule dialog (docs/design/design-table.md §6): the statements of a
//! rule with the parameters to insert; OK writes it into the part.

use super::{change, text_rows};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::params::{ParamError, ParamId};

#[derive(Default)]
pub struct RuleCommand {
    /// The rule being edited; `None` for a new one.
    selected: Option<ParamId>,
    name: String,
    body: String,
    filter: String,
    message: Option<ParamError>,
    // As of the last sync.
    rules: Vec<(ParamId, String)>,
    params: Vec<String>,
}

impl RuleCommand {
    pub fn new() -> RuleCommand {
        RuleCommand::default()
    }
}

impl Command for RuleCommand {
    fn id(&self) -> &'static str {
        "know_rule"
    }

    fn prompt(&self) -> &'static str {
        "prompt_rule"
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

    fn multiline(&self, key: &str) -> bool {
        key == "f_rule_body"
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = Vec::new();
        if !self.rules.is_empty() {
            rows.push(row(
                "f_rule_list",
                FieldValue::List {
                    rows: self.rules.len(),
                    selected: self
                        .selected
                        .and_then(|id| self.rules.iter().position(|r| r.0 == id)),
                },
            ));
        }
        if self.selected.is_some() {
            rows.push(row("f_rule_name", FieldValue::Edit));
        }
        rows.push(row("f_rule_body", FieldValue::Edit));
        rows.push(row("f_fx_filter", FieldValue::Edit));
        rows.push(row(
            "f_know_params",
            FieldValue::List {
                rows: self.params.len(),
                selected: None,
            },
        ));
        if self.selected.is_some() {
            rows.push(row("f_rule_new", FieldValue::Button { enabled: true }));
            rows.push(row("f_rule_delete", FieldValue::Button { enabled: true }));
        }
        if self.message.is_some() {
            rows.push(row("f_know_message", FieldValue::Text));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_rule_name" => self.name.clone(),
            "f_rule_body" => self.body.clone(),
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
            "f_rule_list" => text_rows(self.rules.iter().map(|r| &r.1)),
            "f_know_params" => text_rows(&self.params),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        self.message = None;
        match key {
            "f_rule_list" => {
                let rules = &cx.doc.state.parameters.rules;
                if let Some(r) = row.and_then(|i| rules.get(i)) {
                    self.selected = Some(r.id);
                    self.name = r.name.clone();
                    self.body = cx.doc.knowledge_text(r.id);
                }
            }
            // A click writes the parameter's name into the rule.
            "f_know_params" => {
                if let Some(name) = row.and_then(|i| self.params.get(i)) {
                    if !self.body.is_empty() && !self.body.ends_with([' ', '\n', '(']) {
                        self.body.push(' ');
                    }
                    self.body.push_str(name);
                }
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let table = &cx.doc.state.parameters;
        self.rules = table.rules.iter().map(|r| (r.id, r.name.clone())).collect();
        if !self.rules.iter().any(|r| Some(r.0) == self.selected) {
            self.selected = None;
        }
        let filter = self.filter.trim().to_lowercase();
        self.params = cx
            .doc
            .param_rows_for(&self.filter)
            .into_iter()
            .filter(|p| filter.is_empty() || p.name.to_lowercase().contains(&filter))
            .map(|p| cx.doc.param_name(&p.target))
            .collect();
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.message = None;
        match key {
            "f_rule_name" => self.name = text.to_owned(),
            "f_rule_body" => self.body = text.to_owned(),
            "f_fx_filter" => self.filter = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_rule_delete" => {
                if let Some(id) = self.selected {
                    self.message = change(cx, |doc| doc.delete_param(id)).err();
                }
            }
            "f_rule_new" => {}
            _ => return Ok(Flow::Continue),
        }
        self.selected = None;
        self.name.clear();
        self.body.clear();
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // An empty new rule is nothing to write.
        if self.body.trim().is_empty() && self.selected.is_none() {
            return Ok(Flow::Finish);
        }
        let (selected, body, name) = (self.selected, self.body.clone(), self.name.clone());
        let out = change(cx, |doc| {
            let id = doc.set_rule(selected, &body)?;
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
