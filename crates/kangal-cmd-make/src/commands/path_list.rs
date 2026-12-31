// SPDX-License-Identifier: AGPL-3.0-or-later
//! Kept Tool Paths: what is kept with the part, in the order it is to be
//! done, and which of it is out of date (docs/design/tool-paths.md).

use super::kept_path::{open, state, State};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign, SelItem};
use crate::i18n::{tr, Lang};
use crate::naming::SubName;
use crate::table::{Cell, Table};

const ROWS: &str = "f_pal_list";
const OPEN: &str = "f_pal_open";
const EARLIER: &str = "f_pal_earlier";
const LATER: &str = "f_pal_later";
const AWAY: &str = "f_pal_away";

/// What the list shows of a path.
struct Row {
    name: String,
    command: String,
    state: State,
}

#[derive(Default)]
pub struct PathList {
    rows: Vec<Row>,
    chosen: Option<usize>,
    lang: Lang,
}

impl PathList {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        let paths = &cx.doc.state.shop.paths;
        self.rows = (paths.iter())
            .map(|p| Row {
                name: p.name.clone(),
                command: p.command.clone(),
                state: state(cx, p),
            })
            .collect();
        self.chosen = self.chosen.filter(|i| *i < self.rows.len());
    }

    fn table(&self) -> Table {
        let word = |key: &str| tr(self.lang, key).to_owned();
        let row = |r: &Row| {
            let state = match r.state {
                State::Same => "pal_same",
                State::Changed => "pal_changed",
                State::NoFace => "pal_no_face",
            };
            let cells = [r.name.clone(), word(&r.command), word(state)];
            cells.map(Cell::text).to_vec()
        };
        Table {
            heads: ["pal_col_name", "pal_col_kind", "pal_col_state"]
                .map(word)
                .to_vec(),
            rows: self.rows.iter().map(row).collect(),
        }
    }
}

impl Command for PathList {
    fn id(&self) -> &'static str {
        "make_path_list"
    }

    fn prompt(&self) -> &'static str {
        match self.rows.is_empty() {
            true => "prompt_pal_none",
            false => "prompt_pal",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        self.read(cx);
        self.chosen = (!self.rows.is_empty()).then_some(0);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let on = |enabled| FieldValue::Button { enabled };
        let (rows, selected) = (self.rows.len(), self.chosen);
        let one = selected.and_then(|i| self.rows.get(i));
        let there = one.is_some_and(|r| r.state != State::NoFace);
        vec![
            row(ROWS, FieldValue::List { rows, selected }),
            row(OPEN, on(there)),
            row(EARLIER, on(selected.is_some_and(|i| i > 0))),
            row(LATER, on(selected.is_some_and(|i| i + 1 < rows))),
            row(AWAY, on(selected.is_some())),
        ]
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    fn list_sign(&self, _key: &str, row: usize) -> Option<RowSign> {
        match self.rows.get(row)?.state {
            State::Same => None,
            State::Changed => Some(RowSign::Warning),
            State::NoFace => Some(RowSign::Bad),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == ROWS {
            self.chosen = row.filter(|i| *i < self.rows.len());
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key {
            ROWS => tr(lang, "f_pal_list_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, _key: &str, _value: FieldValue) {}

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some(i) = self.chosen else {
            return Ok(Flow::Continue);
        };
        let paths = &cx.doc.state.shop.paths;
        let Some(path) = paths.get(i).cloned() else {
            return Ok(Flow::Continue);
        };
        let other = match key {
            OPEN => {
                if state(cx, &path) == State::NoFace {
                    return Err("err_pal_no_face");
                }
                let command = open(cx, &path)?;
                cx.selection = vec![SelItem::Sub {
                    feature: path.face.feature,
                    name: SubName::Face(path.face),
                }];
                cx.follow_up = Some(command);
                return Ok(Flow::Finish);
            }
            EARLIER if i > 0 => Some(i - 1),
            LATER if i + 1 < paths.len() => Some(i + 1),
            AWAY => None,
            _ => return Ok(Flow::Continue),
        };
        cx.doc.checkpoint();
        let paths = &mut cx.doc.state.shop.paths;
        match other {
            Some(k) => {
                paths.swap(i, k);
                self.chosen = Some(k);
            }
            None => drop(paths.remove(i)),
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
