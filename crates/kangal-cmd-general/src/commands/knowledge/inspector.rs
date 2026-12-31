// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Knowledge Inspector (docs/design/parameters.md): what a parameter is
//! computed from, what follows it, and what another value would change. It
//! changes nothing until Use This Value.

use super::{change, text_rows};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::params::{ParamError, ParamRef, ParamRow};

#[derive(Default)]
pub struct InspectorCommand {
    selected: Option<ParamRef>,
    /// The value tried.
    tried: Option<f64>,
    filter: String,
    message: Option<ParamError>,
    // As of the last sync.
    shown: Vec<ParamRow>,
    current: Option<ParamRow>,
    /// Something drives the selected parameter: no value can be tried.
    driven: Option<String>,
    texts: Vec<String>,
    sources: Vec<(ParamRef, String)>,
    followers: Vec<(ParamRef, String)>,
    changes: Vec<String>,
}

impl InspectorCommand {
    pub fn new() -> InspectorCommand {
        InspectorCommand::default()
    }
}

impl Command for InspectorCommand {
    fn id(&self) -> &'static str {
        "know_inspector"
    }

    fn prompt(&self) -> &'static str {
        "prompt_inspector"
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
        let at =
            (self.selected.as_ref()).and_then(|t| self.shown.iter().position(|r| &r.target == t));
        let mut rows = vec![
            row("f_fx_filter", FieldValue::Edit),
            row(
                "f_know_params",
                FieldValue::List {
                    rows: self.shown.len(),
                    selected: at,
                },
            ),
        ];
        if let Some(p) = &self.current {
            rows.push(row("f_insp_sources", list(self.sources.len())));
            rows.push(row("f_insp_followers", list(self.followers.len())));
            if self.driven.is_some() {
                rows.push(row("f_insp_driven", FieldValue::Text));
            } else if p.kind.is_number() {
                let v = self.tried.unwrap_or(p.value);
                let value = p.kind.row(v);
                rows.push(row("f_insp_try", value));
                rows.push(row("f_insp_changes", list(self.changes.len())));
                let enabled = !self.changes.is_empty();
                rows.push(row("f_insp_use", FieldValue::Button { enabled }));
            }
        }
        if self.message.is_some() {
            rows.push(row("f_know_message", FieldValue::Text));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_fx_filter" => self.filter.clone(),
            "f_insp_driven" => self.driven.clone().unwrap_or_default(),
            "f_know_message" => (self.message.as_ref())
                .map(|m| m.text(lang))
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_know_params" => text_rows(&self.texts),
            "f_insp_sources" => text_rows(self.sources.iter().map(|s| &s.1)),
            "f_insp_followers" => text_rows(self.followers.iter().map(|s| &s.1)),
            "f_insp_changes" => text_rows(&self.changes),
            _ => Vec::new(),
        }
    }

    /// A row of any of the lists of parameters goes on to that parameter.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let Some(i) = row else { return };
        let to = match key {
            "f_know_params" => self.shown.get(i).map(|r| r.target.clone()),
            "f_insp_sources" => self.sources.get(i).map(|s| s.0.clone()),
            "f_insp_followers" => self.followers.get(i).map(|s| s.0.clone()),
            _ => None,
        };
        if to.is_some() {
            self.selected = to;
            self.tried = None;
            self.message = None;
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let f = cx.options.number_format();
        let doc = &cx.doc;
        let all = doc.param_rows();
        let text = |r: &ParamRow| format!("{}    {}", r.name, f.row_text(r));
        let filter = self.filter.trim().to_lowercase();
        self.current = (self.selected.as_ref())
            .and_then(|t| all.iter().find(|r| &r.target == t))
            .cloned();
        self.sources.clear();
        self.followers.clear();
        self.changes.clear();
        self.driven = None;
        if let Some(p) = &self.current {
            // What is reached through another one stands further in.
            let related = |forward| {
                let found = doc.dependent_params(&p.target, forward).into_iter();
                let rows = found.filter_map(|(t, d)| {
                    let row = all.iter().find(|r| r.target == t)?;
                    let line = format!("{}{}", "    ".repeat(d - 1), text(row));
                    Some((t, line))
                });
                rows.collect::<Vec<_>>()
            };
            self.sources = related(false);
            self.followers = related(true);
            self.driven = doc.driver_of(&p.target).map(|d| match &p.relation {
                Some((_, formula)) => format!("{} = {formula}", d.name),
                None => d.name,
            });
            if let (Some(v), None) = (self.tried, &self.driven) {
                match doc.what_if(&p.target, v) {
                    Ok(changes) => {
                        self.message = None;
                        self.changes = (changes.iter())
                            .map(|c| {
                                let then = f.param_text(c.now.kind, c.then);
                                format!("{}  ->  {then}", text(&c.now))
                            })
                            .collect();
                    }
                    Err(e) => self.message = Some(e),
                }
            }
        }
        self.shown = (all.into_iter())
            .filter(|r| filter.is_empty() || r.name.to_lowercase().contains(&filter))
            .collect();
        self.texts = self.shown.iter().map(text).collect();
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if key == "f_insp_try" {
            self.tried = match value {
                FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => Some(v),
                FieldValue::Integer { value, .. } => Some(value as f64),
                _ => self.tried,
            };
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_fx_filter" {
            self.filter = text.to_owned();
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let ("f_insp_use", Some(target), Some(v)) = (key, self.selected.clone(), self.tried) {
            self.message = change(cx, |doc| doc.set_param_value(&target, v)).err();
            self.tried = None;
        }
        Ok(Flow::Continue)
    }

    /// Only looks: closing it keeps what Use This Value set.
    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
