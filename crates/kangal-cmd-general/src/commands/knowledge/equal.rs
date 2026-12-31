// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equivalent Dimensions (docs/design/parameters.md): numbers of the part
//! that are to stay equal get one parameter that drives them all.

use super::{change, text_rows};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::params::{ParamError, ParamKind, ParamRef, ParamRow};

#[derive(Default)]
pub struct EqualCommand {
    chosen: Vec<ParamRef>,
    /// The value typed; without it the first one's holds.
    value: Option<f64>,
    name: String,
    filter: String,
    message: Option<ParamError>,
    // As of the last sync.
    all: Vec<ParamRow>,
    shown: Vec<usize>,
    texts: Vec<String>,
}

impl EqualCommand {
    pub fn new() -> EqualCommand {
        EqualCommand::default()
    }

    fn row_of(&self, target: &ParamRef) -> Option<&ParamRow> {
        self.all.iter().find(|r| &r.target == target)
    }

    fn first(&self) -> Option<(ParamKind, f64)> {
        let r = self.row_of(self.chosen.first()?)?;
        Some((r.kind, self.value.unwrap_or(r.value)))
    }
}

impl Command for EqualCommand {
    fn id(&self) -> &'static str {
        "know_equal"
    }

    fn prompt(&self) -> &'static str {
        "prompt_equal"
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
        let list = |rows| FieldValue::List {
            rows,
            selected: None,
        };
        let mut rows = vec![row("f_equal_chosen", list(self.chosen.len()))];
        if let Some((kind, v)) = self.first() {
            let value = kind.row(v);
            rows.push(row("f_equal_value", value));
            rows.push(row("f_equal_name", FieldValue::Edit));
        }
        rows.push(row("f_fx_filter", FieldValue::Edit));
        rows.push(row("f_know_params", list(self.shown.len())));
        if self.message.is_some() {
            rows.push(row("f_know_message", FieldValue::Text));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_equal_name" => self.name.clone(),
            "f_fx_filter" => self.filter.clone(),
            "f_know_message" => (self.message.as_ref())
                .map(|m| m.text(lang))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let text = |t: &ParamRef| {
            let at = self.all.iter().position(|r| &r.target == t);
            at.and_then(|i| self.texts.get(i).cloned())
                .unwrap_or_default()
        };
        match key {
            "f_equal_chosen" => {
                let chosen: Vec<String> = self.chosen.iter().map(text).collect();
                text_rows(&chosen)
            }
            "f_know_params" => text_rows(self.shown.iter().filter_map(|i| self.texts.get(*i))),
            _ => Vec::new(),
        }
    }

    /// A click takes a parameter in; one on a parameter taken lets it go.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        self.message = None;
        let Some(i) = row else { return };
        match key {
            "f_equal_chosen" if i < self.chosen.len() => {
                self.chosen.remove(i);
                if self.chosen.is_empty() {
                    self.value = None;
                }
            }
            "f_know_params" => {
                if let Some(r) = self.shown.get(i).and_then(|&i| self.all.get(i)) {
                    self.chosen.push(r.target.clone());
                }
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let f = cx.options.number_format();
        self.all = cx.doc.param_rows();
        self.all.retain(|r| !r.kind.is_words());
        let all = &self.all;
        self.chosen.retain(|t| all.iter().any(|r| &r.target == t));
        let kind = self.first().map(|f| f.0);
        let filter = self.filter.trim().to_lowercase();
        // What something drives already, or nothing may set, is not offered.
        self.shown = (0..self.all.len())
            .filter(|&i| {
                let r = &self.all[i];
                kind.is_none_or(|k| k == r.kind)
                    && !self.chosen.contains(&r.target)
                    && (filter.is_empty() || r.name.to_lowercase().contains(&filter))
                    && cx.doc.driver_of(&r.target).is_none()
                    && !cx.doc.read_only_param(&r.target)
            })
            .collect();
        self.texts = (self.all.iter())
            .map(|r| format!("{}    {}", r.name, f.row_text(r)))
            .collect();
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if key == "f_equal_value" {
            self.value = match value {
                FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => Some(v),
                FieldValue::Integer { value, .. } => Some(value as f64),
                FieldValue::Bool(on) => Some(f64::from(u8::from(on))),
                _ => self.value,
            };
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.message = None;
        match key {
            "f_equal_name" => self.name = text.trim().to_owned(),
            "f_fx_filter" => self.filter = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some((_, value)) = self.first().filter(|_| self.chosen.len() > 1) else {
            return Err("err_equal_two");
        };
        let name = Some(self.name.as_str()).filter(|n| !n.is_empty());
        match change(cx, |doc| doc.make_equal(&self.chosen, name, value)) {
            Ok(_) => Ok(Flow::Finish),
            Err(e) => {
                self.message = Some(e);
                Err("err_knowledge")
            }
        }
    }
}
