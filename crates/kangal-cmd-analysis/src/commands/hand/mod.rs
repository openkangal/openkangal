// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compare with Hand Calculation (docs/design/hand-calculation.md): a study
//! beside a formula from a textbook. The inputs are proposed from the part,
//! its material and the loads and can be typed over; a click on the part
//! says where the study is read. Kept in the tree and in the report.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::{HandCheck, StudyKind};
use crate::command::{
    more_heading, Cell, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, SelFilter,
    SelItem, Sheet, SheetRow,
};
use crate::hand_check::{quantity, work, Design, Origin, Worked};
use crate::i18n::{tr, Lang};
use crate::picture::Words;
use crate::table::Table;
use crate::units::NumberFormat;
use glam::DVec3;
use kangal_handcalc::Typed;
use std::sync::OnceLock;

const NAME: &str = "f_ana_picture_name";
const KIND: &str = "f_ana_hand_kind";
const INPUTS: &str = "f_ana_hand_inputs";
const PROPOSE: &str = "f_ana_hand_propose";
const PLACE: &str = "f_ana_hand_place";
const LARGEST: &str = "f_ana_hand_largest";
const RESULTS: &str = "f_ana_hand_results";
const VERDICT: &str = "f_ana_hand_verdict";
const DOUBTS: &str = "f_ana_hand_doubts";
const FORMULA: &str = "f_ana_hand_formula";
const SOURCE: &str = "f_ana_hand_source";
const ASSUMES: &str = "f_ana_hand_assumes";
const SAVE: &str = "f_ana_probes_save";
/// The column of the inputs that is typed.
const VALUE: usize = 1;

/// The names of the formulas, in their order.
fn kinds() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| kangal_handcalc::all().map(|f| f.name).collect())
}

#[derive(Default)]
pub struct Hand {
    /// The check as the dialog has it; id 0: not in the tree yet.
    draft: HandCheck,
    editing: bool,
    cases: Cases,
    worked: Option<Worked>,
    table: Table,
    format: NumberFormat,
    lang: Lang,
}

impl Hand {
    fn words(&self) -> Words<'_> {
        Words {
            lang: self.lang,
            format: &self.format,
        }
    }

    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        let Some(a) = cx.doc.analysis() else { return };
        self.cases.follow(cx, |_| true);
        self.draft.study = self.cases.chosen().unwrap_or(self.draft.study);
        self.worked = work(a, &self.draft, &cx.analysis);
        let table = self.worked.as_ref().map(|w| w.table(&self.words()));
        self.table = table.unwrap_or_default();
    }

    /// The formula that fits what the study is.
    fn first_formula(&self, cx: &Cx) -> &'static str {
        let study = cx.doc.analysis().and_then(|a| a.study(self.draft.study));
        let Some(study) = study else {
            return "beam";
        };
        let numbers = study.kind.about().gives.numbers;
        if numbers.iter().any(|g| g.id == crate::analysis::LARGEST_K) {
            return "crack";
        }
        if matches!(
            study.kind,
            StudyKind::HeatSteady | StudyKind::HeatOverTime(_)
        ) {
            return "heat_wall";
        }
        match study.gives_stress() {
            true => {
                let own = cx.doc.analysis();
                let design = own.map(|a| Design::of(a, study, &cx.analysis));
                design.and_then(|d| d.formula()).unwrap_or("beam")
            }
            false => "beam_frequency",
        }
    }

    /// The rows of the inputs that are asked for.
    fn input_row(&self, w: &Worked, i: usize) -> SheetRow {
        let input = &w.formula.inputs[i];
        let value = w.input(i, &self.words());
        let from = match w.from[i] {
            Origin::Typed => "ana_from_typed",
            Origin::Design => "ana_from_design",
            Origin::Example => "ana_from_example",
        };
        let choice = matches!(input.typed, Typed::Choice(_));
        SheetRow::of(vec![
            Cell::text(tr(self.lang, input.name)),
            match input.typed {
                Typed::Value(_) => Cell::typed(value, true),
                Typed::Choice(of) => {
                    let options = of.iter().map(|o| tr(self.lang, o));
                    Cell::chosen(value, options, true)
                }
            },
            Cell::text(match choice {
                true => "",
                false => tr(self.lang, from),
            }),
        ])
    }

    /// The number typed as `text` for input `i`.
    fn typed(&self, w: &Worked, i: usize, text: &str) -> Result<f64, &'static str> {
        match w.formula.inputs[i].typed {
            Typed::Value(unit) => {
                let text = text.trim();
                let text = text.strip_suffix("N/mm").unwrap_or(text);
                let value = self.format.parse_quantity(quantity(unit), text);
                value.map_err(|_| "err_ana_hand_value")
            }
            Typed::Choice(of) => {
                let same = |o: &&str| tr(self.lang, o).eq_ignore_ascii_case(text.trim());
                let at = of.iter().position(|o| same(&o));
                at.map(|i| i as f64).ok_or("err_ana_hand_value")
            }
        }
    }
}

impl Command for Hand {
    fn id(&self) -> &'static str {
        "ana_hand"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_hand"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Geometry),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let edited = cx.analysis.edit.take();
        self.cases = Cases::of(cx, |_| true);
        if let Some(own) = edited.and_then(|id| a.hand_check(id)) {
            self.draft = own.clone();
            self.cases.choose(own.study);
            self.editing = true;
        }
        self.draft.study = self.cases.chosen().ok_or("err_ana_only")?;
        if !self.editing {
            self.draft.formula = self.first_formula(cx).to_owned();
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        if self.editing {
            out.push(Field {
                key: NAME,
                value: FieldValue::Edit,
            });
        }
        self.cases.push_field(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        let options = kinds();
        let own = kangal_handcalc::all().position(|f| f.id == self.draft.formula);
        let selected = own.unwrap_or(0);
        push(KIND, FieldValue::Choice { options, selected });
        let Some(w) = &self.worked else {
            push("f_ana_note", FieldValue::Info("ana_hand_unknown"));
            return out;
        };
        let list = |rows| FieldValue::List {
            rows,
            selected: None,
        };
        let rows = w.asked().len();
        push(
            INPUTS,
            FieldValue::Table {
                rows,
                selected: None,
            },
        );
        if !self.draft.typed.is_empty() {
            push(PROPOSE, FieldValue::Button { enabled: true });
        }
        push(PLACE, FieldValue::Text);
        if self.draft.at.is_some() {
            push(LARGEST, FieldValue::Button { enabled: true });
        }
        if !w.results.is_empty() {
            push(RESULTS, list(w.results.len()));
        }
        push(VERDICT, FieldValue::Text);
        if !w.doubts.is_empty() {
            push(DOUBTS, list(w.doubts.len()));
        }
        push(FORMULA, FieldValue::Text);
        push(ASSUMES, list(w.formula.assumes.len()));
        out.push(more_heading());
        out.push(Field {
            key: SOURCE,
            value: FieldValue::Text,
        });
        out.push(Field {
            key: SAVE,
            value: FieldValue::Button {
                enabled: !self.table.rows.is_empty(),
            },
        });
        out
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let Some(w) = &self.worked else {
            return Sheet::default();
        };
        let heads = ["ana_col_input", "ana_col_value", "ana_col_from"];
        Sheet {
            columns: heads.map(|h| tr(self.lang, h).to_owned()).into(),
            rows: w.asked().iter().map(|i| self.input_row(w, *i)).collect(),
        }
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        (row, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let Some(w) = self.worked.as_ref().filter(|_| column == VALUE) else {
            return Ok(());
        };
        let Some(i) = w.asked().get(row).copied() else {
            return Ok(());
        };
        let id = w.formula.inputs[i].id;
        if text.trim().is_empty() {
            // Nothing typed: the proposed value again.
            self.draft.typed.remove(id);
        } else if text.trim() != w.input(i, &self.words()) {
            let value = self.typed(w, i, text)?;
            self.draft.typed.insert(id.to_owned(), value);
        }
        self.read(cx);
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let lines = |all: &[&'static str]| {
            let line = |text: &&'static str| text_row(tr(self.lang, text).to_owned());
            all.iter().map(line).collect()
        };
        match (key, &self.worked) {
            (CASES, _) => self.cases.rows(),
            (RESULTS, _) => self.table.list(),
            (DOUBTS, Some(w)) => lines(&w.doubts),
            (ASSUMES, Some(w)) => lines(w.formula.assumes),
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            RESULTS => self.table.heads.clone(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == CASES {
            self.cases.select(row);
            self.read(cx);
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let (KIND, FieldValue::Choice { selected, .. }) = (key, value) {
            let Some(formula) = kangal_handcalc::all().nth(selected) else {
                return;
            };
            if self.draft.formula != formula.id {
                formula.id.clone_into(&mut self.draft.formula);
                // What was typed for another formula means something else.
                self.draft.typed.clear();
            }
            self.read(cx);
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            PROPOSE => self.draft.typed.clear(),
            LARGEST => self.draft.at = None,
            SAVE => cx.file_request = Some(self.table.save("hand calculation")),
            _ => return Ok(Flow::Continue),
        }
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let (SelItem::Sub { .. }, Some(at)) = (item, cx.pick_at) {
            self.draft.at = Some(at.to_array());
            self.read(cx);
        }
        Flow::Continue
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let worked = self.worked.as_ref();
        match key {
            NAME => self.draft.name.clone(),
            PLACE => match self.draft.at {
                Some(at) => {
                    let q = crate::units::Quantity::Length;
                    let list = self.format.result_list(q, &at);
                    format!("({list}){}", self.format.result_suffix(q))
                }
                None => tr(lang, "ana_hand_at_largest").to_owned(),
            },
            VERDICT => worked.map_or_else(String::new, |w| w.verdict(&self.words())),
            FORMULA => worked.map_or_else(String::new, |w| w.formula.written.to_owned()),
            SOURCE => worked.map_or_else(String::new, |w| w.formula.source.to_owned()),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAME {
            if text.trim().is_empty() {
                return Err("err_ana_no_name");
            }
            text.trim().clone_into(&mut self.draft.name);
        }
        Ok(())
    }

    fn overlay(&self) -> Overlay {
        let at = self.draft.at.map(DVec3::from);
        Overlay {
            points: at.into_iter().collect(),
            ..Overlay::default()
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let own = self.draft.id;
        match next.hand_checks.iter_mut().find(|h| h.id == own) {
            Some(h) => h.clone_from(&self.draft),
            None => {
                (self.draft.id, self.draft.name) = next.name_new(HandCheck::BASE);
                next.hand_checks.push(self.draft.clone());
            }
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
