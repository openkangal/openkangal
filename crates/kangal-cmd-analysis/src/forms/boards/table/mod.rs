// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table of Board Parts (docs/design/boards.md, "The table of the parts"): all
//! parts of a case at once, typed, pasted, taken from another case or read
//! from a file.

mod rows;

use crate::analysis::{Analysis, Filled, Item, ItemId, Load, Study, BOARD_PART};
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request, Sheet};
use crate::commands::analysis_cases::{Cases, KEY as CASES};
use crate::commands::analysis_setup::{write, NO_ANALYSIS};
use crate::i18n::Lang;
use crate::import::idf::{self, Files};
use crate::table::text_row;
use rows::{free_name, of_file, paste, set, sheet, Row, Shown, Words};

const TABLE: &str = "f_ana_board_table";
const SHOWN: &str = "f_ana_board_table_shows";
const ADD: &str = "f_ana_board_add";
const COPY: &str = "f_ana_board_copy";
const REMOVE: &str = "f_ana_board_remove";
const FROM: &str = "f_ana_board_from_case";
const TAKE: &str = "f_ana_board_take";
const FILE: &str = "f_ana_board_file";

pub(super) const ID: &str = "ana_board_parts";

/// Does `study` have parts of a board?
fn takes(study: &Study) -> bool {
    study.takes_load(&Load::Form(Filled::usual(&BOARD_PART)))
}

fn parts_of(study: &Study) -> Vec<Row> {
    let own = |l: &Item<Load>| match l.what {
        Load::Form(part) if part.of.id == BOARD_PART.id => Some(Row {
            id: Some(l.id),
            name: l.name.clone(),
            part,
        }),
        _ => None,
    };
    study.loads.iter().filter_map(own).collect()
}

pub(super) struct PartsTable {
    cases: Cases,
    rows: Vec<Row>,
    words: Words,
    shown: Shown,
    row: Option<usize>,
    /// Other cases with parts, and which of them is chosen.
    others: Vec<(ItemId, String)>,
    from: usize,
    /// Read from files; the second one completes the first.
    files: Files,
}

impl Default for PartsTable {
    fn default() -> PartsTable {
        PartsTable {
            cases: Cases::default(),
            rows: Vec::new(),
            words: Words {
                format: crate::units::NumberFormat::metric(6),
                lang: Lang::En,
            },
            shown: Shown::Heat,
            row: None,
            others: Vec::new(),
            from: 0,
            files: Files::default(),
        }
    }
}

impl PartsTable {
    /// Takes over the parts of the chosen case.
    fn read(&mut self, a: &Analysis) {
        let chosen = self.cases.chosen();
        let study = chosen.and_then(|id| a.study(id));
        self.rows = study.map_or_else(Vec::new, parts_of);
        let other = |s: &&Study| Some(s.id) != chosen && !parts_of(s).is_empty();
        let others = a.studies.iter().filter(other);
        self.others = others.map(|s| (s.id, s.name.clone())).collect();
        self.from = 0;
        self.row = None;
    }

    /// Puts the parts of `more` in; one of the same name takes its values.
    fn join(&mut self, more: Vec<Row>) {
        for m in more {
            match self.rows.iter_mut().find(|r| r.name == m.name) {
                Some(own) => own.part = m.part,
                None => self.rows.push(Row { id: None, ..m }),
            }
        }
    }

    /// A new part beside the last one, as large.
    fn add(&mut self, like: Option<usize>) {
        let known = like.or(self.rows.len().checked_sub(1));
        let part = known.map_or(Filled::usual(&BOARD_PART), |i| {
            let own = self.rows[i].part;
            let s = own.settings;
            own.with("x", s.get("x") + 1.5 * s.get("length"))
                .unwrap_or(own)
        });
        self.rows.push(Row {
            id: None,
            name: free_name(&self.rows, ""),
            part,
        });
        self.row = Some(self.rows.len() - 1);
    }
}

impl Command for PartsTable {
    fn id(&self) -> &'static str {
        ID
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_board_parts"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        self.words = Words {
            format: cx.options.reading_format(),
            lang: cx.options.language,
        };
        self.cases = Cases::of(cx, takes);
        if self.cases.chosen().is_none() {
            return Err(BOARD_PART.no_study);
        }
        self.read(a);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        out.push(row(
            SHOWN,
            FieldValue::Choice {
                options: Shown::KEYS,
                selected: Shown::ALL
                    .iter()
                    .position(|s| *s == self.shown)
                    .unwrap_or(0),
            },
        ));
        out.push(row(
            TABLE,
            FieldValue::Table {
                rows: self.rows.len(),
                selected: self.row,
            },
        ));
        out.push(button(ADD, true));
        out.push(button(COPY, self.row.is_some()));
        out.push(button(REMOVE, self.row.is_some()));
        if !self.others.is_empty() {
            let (rows, selected) = (self.others.len(), Some(self.from));
            out.push(row(FROM, FieldValue::List { rows, selected }));
            out.push(button(TAKE, true));
        }
        out.push(button(FILE, true));
        out
    }

    fn sheet(&self, key: &str) -> Sheet {
        match key {
            TABLE => sheet(&self.rows, self.shown, &self.words),
            _ => Sheet::default(),
        }
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match key {
            TABLE => set(&mut self.rows, self.shown, cell, text, &self.words),
            _ => Ok(()),
        }
    }

    /// A whole table pasted, or the text of a file.
    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if !matches!(key, TABLE | FILE) {
            return Ok(());
        }
        if !idf::is_one(text) {
            self.rows = paste(&self.rows, self.shown, text, &self.words)?;
            return Ok(());
        }
        let more = idf::read(text).map_err(|_| "err_ana_board_file")?;
        if more.board.is_some() {
            self.files.board = more.board;
        }
        self.files.library.extend(more.library);
        if let Some(board) = &self.files.board {
            self.rows = of_file(&self.rows, board, &self.files.library);
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            FROM => self.others.iter().map(|o| text_row(o.1.clone())).collect(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            TABLE => self.row = row.filter(|r| *r < self.rows.len()),
            FROM => self.from = row.unwrap_or(0).min(self.others.len().saturating_sub(1)),
            CASES => {
                self.cases.select(row);
                if let Some(a) = cx.doc.analysis() {
                    self.read(a);
                }
            }
            _ => {}
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        if let (SHOWN, FieldValue::Choice { selected, .. }) = (key, value) {
            self.shown = Shown::ALL.get(selected).copied().unwrap_or_default();
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            ADD => self.add(None),
            COPY => self.add(self.row),
            REMOVE => {
                if let Some(i) = self.row.take().filter(|i| *i < self.rows.len()) {
                    self.rows.remove(i);
                }
            }
            TAKE => {
                let other = self.others.get(self.from).map(|o| o.0);
                let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
                if let Some(study) = other.and_then(|id| a.study(id)) {
                    self.join(parts_of(study));
                }
            }
            FILE => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &["csv", "txt", "emn", "emp", "brd", "lib", "idf"],
                });
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let Some(id) = self.cases.chosen() else {
            return Err(BOARD_PART.no_study);
        };
        // The new ones first take their ids, in the order of the table.
        let ids: Vec<ItemId> = (self.rows.iter())
            .map(|r| r.id.unwrap_or_else(|| next.name_new(BOARD_PART.base).0))
            .collect();
        let study = next.study_mut(id).ok_or(BOARD_PART.no_study)?;
        let is_part = |l: &Item<Load>| l.what.is_form(BOARD_PART.id);
        let old: Vec<Item<Load>> = study.loads.iter().filter(|l| is_part(l)).cloned().collect();
        study.loads.retain(|l| !is_part(l));
        for (r, id) in self.rows.iter().zip(ids) {
            let new = Item {
                id,
                name: r.name.clone(),
                supports: Vec::new(),
                groups: Vec::new(),
                what: Load::Form(r.part),
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            };
            // What else is kept with a part stays.
            study.loads.push(match old.iter().find(|l| l.id == id) {
                Some(l) => Item {
                    name: new.name,
                    what: new.what,
                    ..l.clone()
                },
                None => new,
            });
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
