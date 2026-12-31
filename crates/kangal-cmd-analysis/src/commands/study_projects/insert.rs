// SPDX-License-Identifier: AGPL-3.0-or-later
//! Study from Template (docs/design/study-projects.md): the templates of the
//! analysis, those of this session and of a file; a small form with the
//! values the chosen one asks for; OK makes its studies.

use super::{dialog, list, remember, row, table, INSERT};
use crate::analysis::{Analysis, StudyTemplate, EXTENSION};
use crate::apart::put_into_list;
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request, Sheet, SheetRow,
};
use crate::commands::analysis_cases::text_row;
use crate::commands::analysis_setup::write;
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::leaf_words::Words;
use crate::units::NumberFormat;

const LIST: &str = "f_ana_tpl_list";
const FILE: &str = "f_ana_tpl_file";
const REMOVE: &str = "f_ana_tpl_remove";
const VALUES: &str = "f_ana_tpl_form";
const NOTES: &str = "f_ana_tpl_notes";
const IN_LIST: &str = "f_ana_in_list";

#[derive(Default)]
pub struct InsertStudies {
    offered: Vec<StudyTemplate>,
    /// So many of them are the analysis' own.
    own: usize,
    at: usize,
    /// The chosen one with the values typed.
    template: Option<StudyTemplate>,
    notes: Vec<String>,
    in_list: bool,
    f: NumberFormat,
    lang: Lang,
}

impl InsertStudies {
    fn read(&mut self, cx: &Cx) {
        let Some(a) = cx.doc.analysis() else { return };
        self.f = cx.options.number_format();
        self.lang = cx.options.language;
        let before = self.offered.get(self.at).cloned();
        self.offered.clone_from(&a.templates);
        self.own = self.offered.len();
        for t in &cx.memory.study_templates {
            if !self.offered.contains(t) {
                self.offered.push(t.clone());
            }
        }
        // The one chosen stays chosen, with what was typed.
        let same = before.and_then(|b| self.offered.iter().position(|t| *t == b));
        match same {
            Some(at) => self.at = at,
            None => {
                self.at = 0;
                self.template = None;
            }
        }
        if self.template.is_none() {
            self.template = self.offered.get(self.at).cloned();
        }
        self.notes = self.look(a);
    }

    fn choose(&mut self, at: usize) {
        self.at = at;
        self.template = self.offered.get(at).cloned();
    }

    fn words(&self) -> Words<'_> {
        Words {
            f: &self.f,
            lang: self.lang,
        }
    }

    /// What will not be as it was where the template was made.
    fn look(&self, a: &Analysis) -> Vec<String> {
        let Some(t) = &self.template else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let stands = |i: crate::analysis::Supported| !i.supports.is_empty() || !i.groups.is_empty();
        if !a.has_faces_of(t) && t.chain.supported().any(stands) {
            out.push(tr(self.lang, "ana_tpl_no_faces").to_owned());
        }
        if a.temperature != t.chain.temperature {
            out.push(tr(self.lang, "ana_tpl_other_warmth").to_owned());
        }
        out
    }
}

impl Command for InsertStudies {
    fn id(&self) -> &'static str {
        INSERT
    }

    fn prompt(&self) -> &'static str {
        match self.offered.is_empty() {
            true => "prompt_ana_template_none",
            false => "prompt_ana_template_insert",
        }
    }

    fn request(&self) -> Request {
        dialog()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        if !self.offered.is_empty() {
            out.push(row(LIST, list(self.offered.len(), Some(self.at))));
        }
        out.push(row(FILE, FieldValue::Button { enabled: true }));
        let Some(t) = &self.template else {
            return out;
        };
        let enabled = self.at < self.own;
        out.push(row(REMOVE, FieldValue::Button { enabled }));
        if !t.asked.is_empty() {
            out.push(row(VALUES, table(t.asked.len())));
        }
        if !self.notes.is_empty() {
            out.push(row(NOTES, list(self.notes.len(), None)));
        }
        out.push(row(IN_LIST, FieldValue::Bool(self.in_list)));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == NOTES {
            return self.notes.iter().cloned().map(text_row).collect();
        }
        let name = |t: &StudyTemplate| match t.comment.as_str() {
            "" => text_row(t.name.clone()),
            comment => text_row(format!("{}: {comment}", t.name)),
        };
        self.offered.iter().map(name).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (LIST, Some(at)) = (key, row.filter(|r| *r < self.offered.len())) {
            if at != self.at {
                self.choose(at);
            }
            self.read(cx);
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        let Some(t) = self.template.as_ref().filter(|_| key == VALUES) else {
            return Sheet::default();
        };
        let line = |asked: &crate::analysis::Asked| {
            let w = self.words();
            let now = t.value(asked);
            let text = now.as_ref().map(|v| w.text(v)).unwrap_or_default();
            let is_switch = matches!(
                now.map(|v| v.value),
                Some(crate::analysis::LeafValue::Switch(_))
            );
            let cell = match is_switch {
                true => Cell::chosen(text, [true, false].map(|on| w.yes_or_no(on)), true),
                false => Cell::typed(text, true),
            };
            let limit = |v: Option<f64>| {
                let text = t.value(asked).zip(v).map(|(of, v)| w.limit(&of, v));
                Cell::text(text.unwrap_or_default())
            };
            let name = Cell::text(asked.name.clone());
            SheetRow::of(vec![name, cell, limit(asked.least), limit(asked.most)])
        };
        Sheet {
            columns: [
                "ana_tpl_value",
                "ana_tpl_now",
                "ana_tpl_least",
                "ana_tpl_most",
            ]
            .map(|k| tr(self.lang, k).to_owned())
            .to_vec(),
            rows: t.asked.iter().map(line).collect(),
        }
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        (line, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        const BAD: &str = "err_ana_template_value";
        let Some(t) = self.template.as_ref().filter(|_| key == VALUES) else {
            return Ok(());
        };
        let Some(asked) = t.asked.get(line).cloned().filter(|_| column == 1) else {
            return Ok(());
        };
        let now = t.value(&asked).ok_or(BAD)?;
        let value = self.words().read(text, &now).ok_or(BAD)?;
        if !asked.takes(&value) {
            return Err("err_ana_template_limit");
        }
        let t = self.template.as_mut().ok_or(BAD)?;
        t.set(&asked, &value).map_err(|why| {
            log::info!(target: "kangal_core::analysis", "{}: {why}", asked.name);
            BAD
        })
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (IN_LIST, FieldValue::Bool(on)) = (key, value) {
            self.in_list = on;
        }
    }

    /// The text of the file [`FILE`] asked for.
    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key != FILE {
            return Ok(());
        }
        let file = Document::from_json(text)?;
        let found = file.analysis().map_or(&[][..], |a| &a.templates).to_vec();
        let first = found.first().cloned().ok_or("err_ana_template_file")?;
        for t in found {
            remember(cx, t);
        }
        self.read(cx);
        if let Some(at) = self.offered.iter().position(|t| *t == first) {
            self.choose(at);
        }
        self.read(cx);
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            FILE => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &[EXTENSION],
                });
            }
            // One undo step of its own.
            REMOVE if self.at < self.own => {
                let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
                let gone = next.templates.remove(self.at);
                write(cx, next);
                cx.memory.study_templates.retain(|t| *t != gone);
                self.read(cx);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.template {
            Some(_) => Ok(()),
            None => Err("err_ana_template_none"),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let t = self.template.as_ref().ok_or("err_ana_template_none")?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let done = next.bring(t)?;
        write(cx, next);
        cx.analysis.current = done.studies.last().copied();
        let waits: Vec<String> = done.open.into_iter().chain(done.left_out).collect();
        if !waits.is_empty() {
            cx.note = Some(("note_ana_template_open", waits.join(", ")));
        }
        if self.in_list {
            put_into_list(cx, &done.studies);
        }
        Ok(Flow::Finish)
    }
}
