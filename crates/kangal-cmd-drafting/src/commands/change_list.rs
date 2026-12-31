// SPDX-License-Identifier: AGPL-3.0-or-later
//! List of Changes (`drw_changes`, docs/design/drawing-sheets.md, "List of
//! changes"): what was changed on the drawing, by whom and when, a row each.
//! A click on the sheet gives the chosen change its zone and, when asked for,
//! a flag with its letter there. A row is never given another letter by the
//! program.

use super::dim_rows::{edit, flag};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::drawing_annot::{AnnotKind, Annotation, TextFrame};
use crate::sheet_lists::{next_change, zone, Change};
use glam::DVec2;

const LIST: &str = "f_drw_change_list";
const ADD: &str = "f_drw_change_add";
const REMOVE: &str = "f_drw_change_remove";
const VAULT: &str = "f_drw_change_vault";
const MARK: &str = "f_drw_change_mark";
const TEXTS: [&str; 6] = [
    "f_drw_change_letter",
    "f_drw_change_text",
    "f_drw_change_zone",
    "f_drw_change_date",
    "f_drw_change_who",
    "f_drw_change_approved",
];

#[derive(Default)]
pub struct ChangesTool {
    rows: Vec<Change>,
    chosen: Option<usize>,
    /// The revisions of the drawing the vault knows.
    vault: Vec<Change>,
    /// A click puts a flag there too.
    mark: bool,
    /// The flags asked for: what they say and where, sheet mm.
    flags: Vec<(String, DVec2)>,
    refused: Option<&'static str>,
}

fn cell<'a>(c: &'a mut Change, key: &str) -> Option<&'a mut String> {
    Some(match TEXTS.iter().position(|t| *t == key)? {
        0 => &mut c.letter,
        1 => &mut c.text,
        2 => &mut c.zone,
        3 => &mut c.date,
        4 => &mut c.who,
        _ => &mut c.approved,
    })
}

impl ChangesTool {
    /// Those of the vault that are not listed yet, before the typed ones that
    /// came after them.
    fn take_from_vault(&mut self) {
        let mut at = 0;
        for c in &self.vault {
            match self.rows.iter().position(|r| r.letter == c.letter) {
                Some(there) => at = there + 1,
                None => {
                    self.rows.insert(at, c.clone());
                    at += 1;
                }
            }
        }
        self.chosen = self.rows.len().checked_sub(1);
    }
}

impl Command for ChangesTool {
    fn id(&self) -> &'static str {
        "drw_changes"
    }

    fn prompt(&self) -> &'static str {
        match self.chosen {
            Some(_) => "prompt_drw_change_place",
            None => "prompt_drw_changes",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: self.chosen.is_some(),
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        self.rows = d.changes.clone();
        self.chosen = self.rows.len().checked_sub(1);
        let status = cx.vault.status.as_ref().filter(|_| cx.vault.open);
        self.vault = status.map(|s| s.changes.clone()).unwrap_or_default();
        self.mark = true;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let button = |key, enabled| Field {
            key,
            value: FieldValue::Button { enabled },
        };
        let mut out = vec![
            Field {
                key: LIST,
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            },
            button(ADD, true),
        ];
        if self.chosen.is_some() {
            out.push(button(REMOVE, true));
        }
        if !self.vault.is_empty() {
            let new = |c: &Change| !self.rows.iter().any(|r| r.letter == c.letter);
            out.push(button(VAULT, self.vault.iter().any(new)));
        }
        if self.chosen.is_some() {
            out.extend(TEXTS.map(edit));
            out.push(flag(MARK, self.mark));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (LIST, FieldValue::List { selected, .. }) => {
                self.chosen = selected.filter(|i| *i < self.rows.len());
            }
            (MARK, FieldValue::Bool(b)) => self.mark = b,
            _ => {}
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == LIST {
            self.chosen = row.filter(|i| *i < self.rows.len());
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let row = |c: &Change| {
            let all = [&c.letter, &c.zone, &c.text, &c.date, &c.who];
            let said: Vec<&str> = all.map(String::as_str).into();
            let said = said.into_iter().filter(|t| !t.is_empty());
            ListRow::plain(said.collect::<Vec<_>>().join("  "))
        };
        self.rows.iter().map(row).collect()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            ADD => {
                let day = crate::platform::now_utc().unwrap_or_default();
                self.rows.push(Change {
                    letter: next_change(&self.rows),
                    date: day.chars().take(10).collect(),
                    who: cx.vault.user.clone(),
                    ..Change::default()
                });
                self.chosen = Some(self.rows.len() - 1);
            }
            REMOVE => {
                if let Some(i) = self.chosen.filter(|i| *i < self.rows.len()) {
                    let gone = self.rows.remove(i);
                    self.flags.retain(|(letter, _)| *letter != gone.letter);
                }
                self.chosen = self.rows.len().checked_sub(1);
            }
            VAULT => self.take_from_vault(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        let row = self.chosen.and_then(|i| self.rows.get(i));
        let mut row = row.cloned().unwrap_or_default();
        cell(&mut row, key).cloned().unwrap_or_default()
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        let chosen = self.chosen.filter(|i| *i < self.rows.len());
        let Some(i) = chosen else {
            return Ok(());
        };
        if key == TEXTS[0] {
            let taken = |(k, c): (usize, &Change)| k != i && c.letter == text;
            if text.is_empty() || self.rows.iter().enumerate().any(taken) {
                return Err("err_drw_change_letter");
            }
            let old = self.rows[i].letter.clone();
            for (letter, _) in self.flags.iter_mut().filter(|(l, _)| *l == old) {
                *letter = text.to_owned();
            }
        }
        if let Some(cell) = cell(&mut self.rows[i], key) {
            *cell = text.to_owned();
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let sheet = cx.doc.drawing().map(|d| d.active());
        let row = self.chosen.and_then(|i| self.rows.get_mut(i));
        let (Some(sheet), Some(row)) = (sheet, row) else {
            return Flow::Continue;
        };
        match zone(sheet, p) {
            Some(zone) => row.zone = zone,
            None => self.refused = Some("err_drw_change_zone"),
        }
        if self.mark {
            let letter = row.letter.clone();
            self.flags.retain(|(l, _)| *l != letter);
            self.flags.push((letter, p));
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.rows.iter().any(|c| c.text.trim().is_empty()) {
            return Err("err_drw_change_text");
        }
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        if d.changes == self.rows && self.flags.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        d.changes = self.rows.clone();
        for (letter, at) in std::mem::take(&mut self.flags) {
            let id = d.take_id();
            d.active_mut().annotations.push(Annotation {
                id,
                kind: AnnotKind::Text {
                    text: letter,
                    leader: None,
                    frame: TextFrame::Flag,
                    links: Default::default(),
                    height: 0.0,
                    width: 0.0,
                },
                at: at.to_array(),
                lost: false,
                pen: None,
            });
        }
        d.dress();
        Ok(Flow::Finish)
    }
}
