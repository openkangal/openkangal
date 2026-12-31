// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values over Computations (docs/design/analysis-results-kept.md, "Over the
//! computations"): what each computation of a study gave, one value of it as a
//! curve, and how the last stands against an earlier one. A study that is out
//! of date can be looked at too: the numbers are those of then.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::Study;
use crate::analysis_state::current_solution;
use crate::command::{Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::Lang;
use crate::picture::Words;
use crate::run_tables::{change, chart, followed, table, Followed};
use crate::table::Table;

const RUNS: &str = "f_ana_runs";
const VALUE: &str = "f_ana_runs_value";
const CHANGE: &str = "f_ana_runs_change";
const CURVE: &str = "f_ana_runs_curve";
const SAVE: &str = "f_ana_runs_save";
const FORGET: &str = "f_ana_runs_forget";
const FORGET_BEFORE: &str = "f_ana_runs_forget_before";

#[derive(Default)]
pub struct EarlierRuns {
    cases: Cases,
    name: String,
    table: Table,
    /// The computation the last one is held against; none: the one before it.
    row: Option<usize>,
    values: Vec<Followed>,
    value: usize,
    curve: Option<Chart>,
    change: Option<String>,
    /// The study is no longer what the last one was computed from.
    old: bool,
}

fn has_runs(s: &Study) -> bool {
    !s.runs.is_empty()
}

impl EarlierRuns {
    fn read(&mut self, cx: &Cx) {
        self.cases.follow(cx, has_runs);
        let format = cx.options.reading_format();
        let words = Words {
            lang: cx.options.language,
            format: &format,
        };
        let a = cx.doc.analysis();
        let Some(study) = a.and_then(|a| a.study(self.cases.chosen()?)) else {
            *self = EarlierRuns::default();
            return;
        };
        self.name.clone_from(&study.name);
        self.old = a.is_some_and(|a| current_solution(a, study, &cx.analysis).is_none());
        self.table = table(study, &words);
        self.row = self.row.filter(|r| *r < study.runs.len());
        self.values = followed(study, &words);
        self.value = self.value.min(self.values.len().saturating_sub(1));
        let value = self.values.get(self.value);
        self.curve = value.and_then(|v| chart(study, v, &words));
        let against = self.row.or(study.runs.len().checked_sub(2));
        self.change = value
            .zip(against)
            .and_then(|(v, row)| change(study, v, row, &words));
    }

    /// Takes the computations in `rows` out of the study, one undo step.
    fn forget(&mut self, cx: &mut Cx, rows: std::ops::Range<usize>) {
        let mut next = match cx.doc.analysis() {
            Some(a) => a.clone(),
            None => return,
        };
        let study = self.cases.chosen().and_then(|id| next.study_mut(id));
        let Some(study) = study.filter(|s| !rows.is_empty() && rows.end <= s.runs.len()) else {
            return;
        };
        study.runs.drain(rows);
        self.row = None;
        write(cx, next);
        self.read(cx);
    }
}

impl Command for EarlierRuns {
    fn id(&self) -> &'static str {
        "ana_runs"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_runs"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, has_runs);
        self.cases.chosen().ok_or("err_ana_no_runs")?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let button = |enabled| FieldValue::Button { enabled };
        let list = |rows, selected| FieldValue::List { rows, selected };
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        let runs = self.table.rows.len();
        if runs == 0 {
            out.push(field("f_ana_status", FieldValue::Info("err_ana_no_runs")));
            return out;
        }
        if self.old {
            out.push(field("f_ana_note", FieldValue::Info("ana_note_runs_old")));
        }
        out.push(field(RUNS, list(runs, self.row)));
        if !self.values.is_empty() {
            out.push(field(VALUE, list(self.values.len(), Some(self.value))));
        }
        if self.change.is_some() {
            out.push(field(CHANGE, FieldValue::Text));
        }
        if self.curve.is_some() {
            out.push(field(CURVE, FieldValue::Chart));
        } else {
            out.push(field("f_ana_note", FieldValue::Info("ana_note_one_run")));
        }
        out.push(field(SAVE, button(true)));
        out.push(field(FORGET, button(self.row.is_some())));
        out.push(field(FORGET_BEFORE, button(runs > 1)));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            RUNS => self.table.list(),
            VALUE => {
                let names = self.values.iter().map(|v| v.name.clone());
                names.map(text_row).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            RUNS => self.table.heads.clone(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CASES, _) => {
                self.cases.select(row);
                (self.row, self.value) = (None, 0);
            }
            // A second click lets the row go.
            (RUNS, _) => self.row = row.filter(|r| self.row != Some(*r)),
            (VALUE, Some(i)) => self.value = i,
            _ => return,
        }
        self.read(cx);
    }

    fn chart(&self, _key: &str) -> Chart {
        self.curve.clone().unwrap_or_default()
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            CHANGE => self.change.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match (key, self.row) {
            (SAVE, _) => {
                cx.file_request = Some(self.table.save(&format!("{} computations", self.name)));
            }
            (FORGET, Some(row)) => self.forget(cx, row..row + 1),
            // All but the last one, or all before the chosen one.
            (FORGET_BEFORE, row) => {
                let last = self.table.rows.len().saturating_sub(1);
                self.forget(cx, 0..row.unwrap_or(last));
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
