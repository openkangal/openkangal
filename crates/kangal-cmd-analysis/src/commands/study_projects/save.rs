// SPDX-License-Identifier: AGPL-3.0-or-later
//! Save Studies as Template (docs/design/study-projects.md): which studies go
//! in, with all whose results go into them, and which of their values the
//! form asks for.

use super::{dialog, remember, row, table, usual_name, SAVE};
use crate::analysis::{Asked, AskedValue, ItemId, LeafValue, StudyTemplate, EXTENSION};
use crate::analysis_state::current;
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, FileRequest, Flow, Request, Sheet, SheetRow,
};
use crate::commands::analysis_setup::write;
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::leaf_words::Words;
use crate::units::NumberFormat;

const NAME: &str = "f_ana_tpl_name";
const COMMENT: &str = "f_ana_tpl_comment";
const STUDIES: &str = "f_ana_tpl_studies";
const VALUES: &str = "f_ana_tpl_values";
const FILE: &str = "f_ana_tpl_to_file";

#[derive(Default)]
pub struct SaveStudies {
    name: String,
    comment: String,
    studies: Vec<(ItemId, String)>,
    /// Those chosen; what goes into them comes along.
    picked: Vec<ItemId>,
    template: Option<StudyTemplate>,
    offered: Vec<Asked>,
    /// Those the form asks for, with their names.
    asked: Vec<Asked>,
    f: NumberFormat,
    lang: Lang,
}

fn is_same(a: &Asked, b: &Asked) -> bool {
    (a.study, a.item, &a.path) == (b.study, b.item, &b.path)
}

impl SaveStudies {
    fn read(&mut self, cx: &Cx) {
        let Some(a) = cx.doc.analysis() else { return };
        self.f = cx.options.number_format();
        self.lang = cx.options.language;
        let all = a.studies.iter();
        self.studies = all.map(|s| (s.id, s.name.clone())).collect();
        self.picked.retain(|id| a.study(*id).is_some());
        self.template = None;
        self.offered.clear();
        if self.picked.is_empty() {
            return;
        }
        let t = a.template_of(&self.name, &self.picked);
        self.offered = t.offered();
        for o in &mut self.offered {
            o.name = usual_name(&t, o, self.lang);
        }
        let offered = &self.offered;
        self.asked.retain(|k| offered.iter().any(|o| is_same(o, k)));
        self.template = Some(t);
    }

    fn words(&self) -> Words<'_> {
        Words {
            f: &self.f,
            lang: self.lang,
        }
    }

    fn is_asked(&self, of: &Asked) -> Option<&Asked> {
        self.asked.iter().find(|a| is_same(a, of))
    }

    fn ready(&self) -> Result<(), &'static str> {
        match (&self.template, self.name.is_empty()) {
            (None, _) => Err("err_ana_template_empty"),
            (_, true) => Err("err_ana_template_name"),
            _ => Ok(()),
        }
    }

    /// With the values in the order they are offered in.
    fn finished(&self) -> Result<StudyTemplate, &'static str> {
        self.ready()?;
        let mut t = self.template.clone().ok_or("err_ana_template_empty")?;
        t.name.clone_from(&self.name);
        t.comment.clone_from(&self.comment);
        let asked = self.offered.iter().filter_map(|o| self.is_asked(o));
        t.asked = asked.cloned().collect();
        Ok(t)
    }

    fn yes_or_no(&self, on: bool) -> Cell {
        let w = self.words();
        let both = [true, false].map(|on| w.yes_or_no(on));
        Cell::chosen(w.yes_or_no(on), both, true)
    }

    /// The cell of a limit; one of a value that is not asked for, or no
    /// number, cannot be typed.
    fn limit(&self, t: &StudyTemplate, of: &Asked, limit: Option<Option<f64>>) -> Cell {
        let now = t.value(of);
        let is_number =
            |v: &AskedValue| matches!(v.value, LeafValue::Number(_) | LeafValue::Count(_));
        let Some(now) = now.filter(is_number) else {
            return Cell::default();
        };
        let text = limit.flatten().map(|v| self.words().limit(&now, v));
        Cell::typed(text.unwrap_or_default(), limit.is_some())
    }

    /// An empty text takes the limit away.
    fn set_limit(&mut self, line: usize, least: bool, text: &str) -> Result<(), &'static str> {
        const BAD: &str = "err_ana_template_limits";
        let t = self.template.as_ref().ok_or(BAD)?;
        let of = self.offered.get(line).ok_or(BAD)?;
        let now = t.value(of).ok_or(BAD)?;
        let limit = match text.is_empty() {
            true => None,
            false => Some(self.words().read_limit(text, &now).ok_or(BAD)?),
        };
        let own = self.asked.iter_mut().find(|a| is_same(a, of)).ok_or(BAD)?;
        let mut next = own.clone();
        match least {
            true => next.least = limit,
            false => next.most = limit,
        }
        // What it is now is within, so the form can be left as it is.
        if !next.takes(&now.value) {
            return Err(BAD);
        }
        *own = next;
        Ok(())
    }

    fn turn(&mut self, line: usize, on: bool) {
        let Some((id, _)) = self.studies.get(line) else {
            return;
        };
        let id = *id;
        self.picked.retain(|p| *p != id);
        if on {
            self.picked.push(id);
        }
    }

    fn ask(&mut self, line: usize, on: bool) {
        let Some(of) = self.offered.get(line).cloned() else {
            return;
        };
        let was = self.is_asked(&of).is_some();
        match (was, on) {
            (true, false) => self.asked.retain(|a| !is_same(a, &of)),
            (false, true) => self.asked.push(of),
            _ => {}
        }
    }
}

impl Command for SaveStudies {
    fn id(&self) -> &'static str {
        SAVE
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_template_save"
    }

    fn request(&self) -> Request {
        dialog()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let study = current(a, &cx.analysis).ok_or("err_ana_template_empty")?;
        self.name.clone_from(&study.name);
        self.picked = vec![study.id];
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let enabled = self.ready().is_ok();
        vec![
            row(NAME, FieldValue::Edit),
            row(COMMENT, FieldValue::Edit),
            row(STUDIES, table(self.studies.len())),
            row(VALUES, table(self.offered.len())),
            row(FILE, FieldValue::Button { enabled }),
        ]
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            COMMENT => self.comment.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        match key {
            NAME if text.is_empty() => return Err("err_ana_template_name"),
            NAME => text.clone_into(&mut self.name),
            COMMENT => text.clone_into(&mut self.comment),
            _ => {}
        }
        Ok(())
    }

    fn sheet(&self, key: &str) -> Sheet {
        let heads = |keys: &[&str]| keys.iter().map(|k| tr(self.lang, k).to_owned()).collect();
        let Some(t) = &self.template else {
            let line = |s: &(ItemId, String)| {
                SheetRow::of(vec![Cell::text(s.1.clone()), self.yes_or_no(false)])
            };
            let rows = match key {
                STUDIES => self.studies.iter().map(line).collect(),
                _ => Vec::new(),
            };
            return Sheet {
                columns: heads(&["ana_tpl_study", "ana_tpl_in"]),
                rows,
            };
        };
        match key {
            STUDIES => {
                let line = |s: &(ItemId, String)| {
                    let is_in = t.chain.study(s.0).is_some();
                    SheetRow::of(vec![Cell::text(s.1.clone()), self.yes_or_no(is_in)])
                };
                Sheet {
                    columns: heads(&["ana_tpl_study", "ana_tpl_in"]),
                    rows: self.studies.iter().map(line).collect(),
                }
            }
            VALUES => {
                let line = |o: &Asked| {
                    let asked = self.is_asked(o);
                    let name = asked.unwrap_or(o).name.clone();
                    let now = t.value(o).map(|v| self.words().text(&v));
                    SheetRow::of(vec![
                        Cell::typed(name, asked.is_some()),
                        Cell::text(now.unwrap_or_default()),
                        self.yes_or_no(asked.is_some()),
                        self.limit(t, o, asked.map(|a| a.least)),
                        self.limit(t, o, asked.map(|a| a.most)),
                    ])
                };
                Sheet {
                    columns: heads(&[
                        "ana_tpl_value",
                        "ana_tpl_now",
                        "ana_tpl_asked",
                        "ana_tpl_least",
                        "ana_tpl_most",
                    ]),
                    rows: self.offered.iter().map(line).collect(),
                }
            }
            _ => Sheet::default(),
        }
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        key: &str,
        (line, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let text = text.trim();
        let on = text.eq_ignore_ascii_case(self.words().yes_or_no(true));
        match (key, column) {
            (STUDIES, 1) => {
                self.turn(line, on);
                self.read(cx);
            }
            (VALUES, 2) => self.ask(line, on),
            (VALUES, 3 | 4) => return self.set_limit(line, column == 3, text),
            (VALUES, 0) if text.is_empty() => return Err("err_ana_template_name"),
            (VALUES, 0) => {
                self.ask(line, true);
                let of = self.offered.get(line);
                let own = of.and_then(|o| self.asked.iter_mut().find(|a| is_same(a, o)));
                if let Some(own) = own {
                    text.clone_into(&mut own.name);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == FILE {
            let t = self.finished()?;
            let mut file = Document::new_analysis(t.name.clone());
            let a = file.analysis_mut().ok_or("err_ana_only")?;
            a.templates.push(t.clone());
            cx.file_request = Some(FileRequest::Export {
                name: t.name,
                extension: EXTENSION,
                bytes: file.to_json().into_bytes(),
            });
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.ready())
    }

    /// It is kept in the analysis, over one of the same name.
    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let t = self.finished()?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        match next.templates.iter_mut().find(|o| o.name == t.name) {
            Some(old) => *old = t.clone(),
            None => next.templates.push(t.clone()),
        }
        write(cx, next);
        remember(cx, t);
        Ok(Flow::Finish)
    }
}
