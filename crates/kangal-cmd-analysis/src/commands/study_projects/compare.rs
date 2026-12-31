// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compare Studies (docs/design/study-projects.md): the settings two studies
//! of the analysis do not have in common, side by side. It changes nothing.

use super::{dialog, list, row, table, COMPARE};
use crate::analysis::ItemId;
use crate::analysis_state::current;
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, Flow, ListRow, Request, Sheet, SheetRow,
};
use crate::commands::analysis_cases::text_row;
use crate::i18n::{tr, Lang};
use crate::leaf_words::Words;
use crate::study_compare::{differences, outcomes, Difference, Outcome};

const FIRST: &str = "f_ana_cmp_first";
const SECOND: &str = "f_ana_cmp_second";
const ROWS: &str = "f_ana_cmp_rows";
const RESULTS: &str = "f_ana_cmp_results";
const NONE: &str = "f_ana_cmp_none";

#[derive(Default)]
pub struct CompareStudies {
    studies: Vec<(ItemId, String)>,
    chosen: [Option<ItemId>; 2],
    rows: Vec<Difference>,
    results: Vec<Outcome>,
    lang: Lang,
}

impl CompareStudies {
    fn read(&mut self, cx: &Cx) {
        let Some(a) = cx.doc.analysis() else { return };
        self.lang = cx.options.language;
        let all = a.studies.iter();
        self.studies = all.map(|s| (s.id, s.name.clone())).collect();
        for chosen in &mut self.chosen {
            *chosen = chosen.filter(|id| a.study(*id).is_some());
        }
        let [first, second] = self.chosen.map(|id| id.and_then(|id| a.study(id)));
        self.results.clear();
        self.rows = match first.zip(second) {
            Some((first, second)) => {
                let f = cx.options.reading_format();
                let w = Words {
                    f: &f,
                    lang: self.lang,
                };
                self.results = outcomes(a, [first, second], &cx.analysis, &w);
                differences(a, [first, second], cx.analysis.source.as_ref(), w)
            }
            None => Vec::new(),
        };
    }

    fn at(&self, which: usize) -> Option<usize> {
        let id = self.chosen[which]?;
        self.studies.iter().position(|s| s.0 == id)
    }

    fn name(&self, which: usize) -> String {
        let at = self.at(which);
        at.map_or_else(String::new, |i| self.studies[i].1.clone())
    }
}

impl Command for CompareStudies {
    fn id(&self) -> &'static str {
        COMPARE
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_compare_studies"
    }

    fn request(&self) -> Request {
        dialog()
    }

    /// The current study and the next one.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        if a.studies.len() < 2 {
            return Err("err_ana_compare_two");
        }
        let first = current(a, &cx.analysis).map(|s| s.id);
        let others = a.studies.iter().map(|s| s.id);
        let before = others.clone().take_while(|id| Some(*id) != first).count();
        let second = others.cycle().nth(before + 1);
        self.chosen = [first, second];
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let found = match self.rows.is_empty() {
            true => row(NONE, FieldValue::Info("ana_cmp_same")),
            false => row(ROWS, table(self.rows.len())),
        };
        let all = self.studies.len();
        let mut out = vec![
            row(FIRST, list(all, self.at(0))),
            row(SECOND, list(all, self.at(1))),
            found,
        ];
        if !self.results.is_empty() {
            out.push(row(RESULTS, table(self.results.len())));
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.studies.iter().map(|s| text_row(s.1.clone())).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        let which = match key {
            FIRST => 0,
            SECOND => 1,
            _ => return,
        };
        if let Some((id, _)) = row.and_then(|i| self.studies.get(i)) {
            self.chosen[which] = Some(*id);
            self.read(cx);
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        let head = |key: &str| tr(self.lang, key).to_owned();
        if key == RESULTS {
            let line = |o: &Outcome| {
                let [first, second, more] = o.values.clone();
                let cells = [o.name.clone(), first, second, more, o.part.clone()];
                SheetRow::of(cells.map(Cell::text).to_vec())
            };
            return Sheet {
                columns: vec![
                    head("ana_cmp_result"),
                    self.name(0),
                    self.name(1),
                    head("ana_cmp_more"),
                    head("ana_cmp_part"),
                ],
                rows: self.results.iter().map(line).collect(),
            };
        }
        let line = |d: &Difference| {
            let [first, second] = d.values.clone();
            SheetRow::of([d.what.clone(), first, second].map(Cell::text).to_vec())
        };
        Sheet {
            columns: vec![head("ana_cmp_setting"), self.name(0), self.name(1)],
            rows: self.rows.iter().map(line).collect(),
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }
}
