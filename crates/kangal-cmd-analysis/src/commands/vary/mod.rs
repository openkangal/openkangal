// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameter Study (docs/design/parameter-study.md): the cases computed for
//! several values of anything of the design or the analysis, as a table and
//! a chart, held against limits and put in an order, and the value at which
//! a result reaches a limit. What was computed is kept in the tree at once;
//! the design changes only by Give to the Model.
//!
//! `choosing.rs` has the rows that say what is varied, `judging.rs` those
//! that say what a design is judged by, `planning.rs` those that say which
//! designs there are, `following.rs` those of their meshes, `trusting.rs` which input matters, `answering.rs` the
//! result over the inputs, `relating.rs` what must hold between them,
//! `scattering.rs` how they scatter and what was measured, `showing.rs` the
//! rows of the designs, `computing.rs` what the buttons do.

mod answering;
mod choosing;
mod computing;
mod following;
mod judging;
mod planning;
mod relating;
mod scattering;
mod showing;
mod trusting;

use super::analysis_marks::Marks;
use crate::analysis::{Analysis, DesignOutcome, DesignRow, ItemId, ParameterStudy};
use crate::analysis_source::Source;
use crate::analysis_state::designs_hold;
use crate::command::{
    Chart, Command, Cx, Dot, Field, FieldValue, FileRequest, Flow, ListRow, Request, RowSign,
};
use crate::i18n::Lang;
use crate::parameter_study::listing::{chart, one_design, table};
use crate::parameter_study::results::refused;
use crate::parameter_study::Setting;
use crate::table::Table;
use crate::units::{NumberFormat, Quantity as Q};
use choosing::Choosing;
use judging::Judging;
use relating::Relating;
use scattering::Scattering;
use showing::{chooses_cells, materials_moved};
use trusting::Trusting;

const NAME: &str = "f_ana_picture_name";
const SHEET: &str = "f_ana_vary_sheet";
const SHEET_WHY: &str = "f_ana_vary_sheet_why";
const CASES: &str = "f_ana_vary_cases";
const TOTAL: &str = "f_ana_vary_total";
const SIZES: &str = "f_ana_vary_sizes";
const COMPUTE: &str = "f_ana_vary_compute";
const TABLE: &str = "f_ana_vary_table";
const WHY: &str = "f_ana_vary_why";
const ONE: &str = "f_ana_vary_one";
const APPLY: &str = "f_ana_vary_apply";
const FINER: &str = "f_ana_vary_finer";
const CLEAR: &str = "f_ana_vary_clear";
const SAVE: &str = "f_ana_probes_save";
const CHART: &str = "f_ana_vary_chart";
const JUDGED_HEAD: &str = "f_ana_vary_judged_head";
const SEARCH: &str = "f_ana_vary_search";
const FOUND: &str = "f_ana_vary_found";

pub struct Vary {
    /// The study as the dialog has it; id 0: not in the tree yet.
    draft: ParameterStudy,
    /// Opened on one of the tree: its name can be changed.
    editing: bool,
    choosing: Choosing,
    judging: Judging,
    trusting: Trusting,
    relating: Relating,
    scattering: Scattering,
    /// Designs that break a relation.
    left_out: usize,
    cases: Marks,
    /// The designs asked for; else why there are none, in words.
    wanted: Result<Vec<Vec<f64>>, String>,
    /// The design of the table that is chosen.
    row: Option<usize>,
    /// The numbers hold for the design and the cases as they are.
    holds: bool,
    table: Table,
    /// The place of each row in the order of the designs, and is it refused?
    signs: Vec<(Option<usize>, bool)>,
    /// Everything the chosen design gave.
    one: Table,
    chart: Chart,
    /// What the last search found, in words.
    found: String,
    /// What was wrong with the table of designs read last, in words.
    sheet_why: String,
    /// The analysis as it is, for the names and quantities in the rows.
    analysis: Analysis,
    source: Option<Source>,
    format: NumberFormat,
    lang: Lang,
}

impl Default for Vary {
    fn default() -> Self {
        Vary {
            draft: ParameterStudy {
                follow: Some(ParameterStudy::KEPT),
                ..ParameterStudy::default()
            },
            editing: false,
            choosing: Choosing::default(),
            judging: Judging::default(),
            trusting: Trusting::default(),
            relating: Relating::default(),
            scattering: Scattering::default(),
            left_out: 0,
            cases: Marks::default(),
            wanted: Ok(Vec::new()),
            row: None,
            holds: false,
            table: Table::default(),
            signs: Vec::new(),
            one: Table::default(),
            chart: Chart::default(),
            found: String::new(),
            sheet_why: String::new(),
            analysis: Analysis::new(),
            source: None,
            format: NumberFormat::default(),
            lang: Lang::default(),
        }
    }
}

impl Vary {
    fn setting(&self) -> Setting<'_> {
        Setting {
            analysis: &self.analysis,
            lang: self.lang,
            format: &self.format,
        }
    }

    /// Brings what is shown up to date with the document and the draft.
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        let Some(a) = cx.doc.analysis() else { return };
        self.analysis.clone_from(a);
        self.source = cx.analysis.source.clone();
        let source = self.source.as_ref();
        let varied = &self.draft.varied;
        self.choosing.read(a, source, varied, &self.format);
        self.choosing.open_library(cx, varied);
        let studies = a.studies.iter();
        self.cases
            .set_rows(studies.map(|s| (s.id, s.name.clone())).collect());
        self.holds = source.is_some_and(|s| designs_hold(a, &self.draft, s));
        self.wanted = (self.draft.wanted(a)).map_err(|e| planning::why_none(&e, self.lang));
        self.left_out = self.draft.left_out(a);
        let setting = Setting {
            analysis: a,
            lang: self.lang,
            format: &self.format,
        };
        self.judging.read(&setting, &self.draft);
        let chosen = &self.judging.chosen;
        self.table = table(&setting, &self.draft, chosen, false);
        self.chart = chart(&setting, &self.draft, chosen);
        self.row = self.row.filter(|i| *i < self.table.rows.len());
        self.trusting.read(&setting, &self.draft, chosen, self.row);
        (self.scattering).read(&setting, &self.draft, chosen, &self.trusting);
        self.one = match self.row {
            Some(row) => one_design(&setting, &self.draft, row),
            None => Table::default(),
        };
        let places = a.places(&self.draft);
        let refused = |r: &DesignRow| {
            matches!(r.outcome, DesignOutcome::Failed(_)) || !a.broken(&self.draft, r).is_empty()
        };
        let rows = self.rows_of_table().iter().zip(places);
        let signs = rows.map(|(r, place)| (place, refused(r))).collect();
        self.signs = signs;
    }

    fn rows_of_table(&self) -> &[DesignRow] {
        self.draft.outcome.as_ref().map_or(&[], |t| &t.rows)
    }

    fn chosen_row(&self) -> Option<&DesignRow> {
        self.rows_of_table().get(self.row?)
    }

    /// Other parameters: the rows of the table are not of these.
    fn varied_changed(&mut self) {
        self.draft.outcome = None;
        self.draft.forget_lost_inputs();
        self.trusting.forget();
        self.row = None;
        self.found.clear();
    }

    /// A value of the result that is judged some design has.
    fn near(&self) -> Option<f64> {
        let (a, chosen) = (&self.analysis, &self.judging.chosen);
        let mut rows = self.rows_of_table().iter();
        rows.find_map(|r| a.result_of(&self.draft, r, chosen))
    }
}

impl Command for Vary {
    fn id(&self) -> &'static str {
        "ana_vary"
    }

    fn prompt(&self) -> &'static str {
        match self.draft.varied.is_empty() {
            true => "prompt_ana_vary",
            false => "prompt_ana_vary_compute",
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
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let edited = cx.analysis.edit.take();
        if let Some(own) = edited.and_then(|id| a.parameter_study(id)) {
            self.draft = own.clone();
            self.editing = true;
        }
        let marked: Vec<ItemId> = a.cases_of(&self.draft);
        self.read(cx);
        self.cases.mark_only(&marked);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let field = |key, value| Field { key, value };
        if self.editing {
            out.push(field(NAME, FieldValue::Edit));
        }
        self.choosing.push_rows(&self.draft.varied, &mut out);
        if self.draft.varied.is_empty() {
            return out;
        }
        if self.draft.plan.is_some() {
            // A plan has its own number of values.
            out.retain(|f| f.key != choosing::COUNT);
        }
        planning::push_rows(&self.draft, &mut out);
        self.relating.push_rows(&self.draft, &mut out);
        if self.cases.list().len() > 1 {
            out.push(field(CASES, self.cases.field()));
        }
        out.push(field(SHEET, FieldValue::Button { enabled: true }));
        if !self.sheet_why.is_empty() {
            out.push(field(SHEET_WHY, FieldValue::Text));
        }
        out.push(field(TOTAL, FieldValue::Text));
        if !self.sizes_text().is_empty() {
            out.push(field(SIZES, FieldValue::Text));
        }
        following::push_rows(&self.analysis, &self.draft, &mut out);
        if chooses_cells(&self.analysis, &self.draft) {
            out.push(field("f_ana_note", FieldValue::Info("ana_vary_own_cells")));
        }
        out.push(field(COMPUTE, FieldValue::Button { enabled: true }));
        self.judged_rows(&mut out);
        self.table_rows(&mut out);
        self.trusting.push_rows(&mut out);
        self.scattering.push_rows(&self.draft, &mut out);
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Q> {
        match key {
            judging::LIMIT => Some(self.judging.quantity()),
            scattering::WIDE => Some(self.scattering.quantity()),
            key => self.choosing.quantity(key),
        }
    }

    fn live_text(&self, key: &str) -> bool {
        matches!(key, choosing::FIND | choosing::MATERIAL_SEARCH)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.list(),
            TABLE => self.table.list(),
            ONE => self.one.list(),
            judging::RESULTS => self.judging.rows(&self.draft, &self.format, self.lang),
            trusting::INPUTS | trusting::TABLE => self.trusting.rows(key),
            answering::INPUTS => self.trusting.answering.list(),
            relating::RELATIONS => Relating::rows(&self.setting(), &self.draft),
            scattering::INPUTS | scattering::BACK_TABLE => self.scattering.list(key),
            key => {
                let rows = self.choosing.rows(&self.setting(), &self.draft, key);
                rows.unwrap_or_default()
            }
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        match key {
            TABLE => self.table.heads.clone(),
            ONE => self.one.heads.clone(),
            judging::RESULTS => Judging::columns(lang),
            trusting::TABLE => self.trusting.columns(),
            answering::INPUTS => answering::Answering::columns(lang),
            scattering::INPUTS | scattering::BACK_TABLE => self.scattering.columns(key, lang),
            key => Choosing::columns(key, lang),
        }
    }

    fn chart(&self, key: &str) -> Chart {
        match key {
            trusting::CHART => self.trusting.chart(),
            scattering::CHART | scattering::BACK_CHART => self.scattering.chart(key),
            _ => self.chart.clone(),
        }
    }

    fn chart_dots(&self, key: &str) -> Vec<Dot> {
        match key {
            trusting::CHART => self.trusting.dots(),
            _ => Vec::new(),
        }
    }

    fn pick_dot(&mut self, _key: &str, at: usize) -> Result<(), &'static str> {
        // The design of that point is the one chosen in the table.
        self.choose_design(self.trusting.answering.row_of(at));
        Ok(())
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        match key {
            CASES => self.cases.sign(row),
            trusting::INPUTS => self.trusting.sign(row),
            TABLE => match self.signs.get(row)? {
                (Some(1), _) => Some(RowSign::Best),
                (_, true) => Some(RowSign::Bad),
                _ => None,
            },
            key => {
                let taken = self.choosing.is_taken(&self.draft.varied, key, row);
                taken.then_some(RowSign::Chosen)
            }
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (choosing::OFFERED, Some(i)) => {
                let varied = &mut self.draft.varied;
                if self.choosing.choose(varied, i, &cx.library) {
                    self.varied_changed();
                }
            }
            (choosing::VARIED, Some(i)) if i < self.draft.varied.len() => self.choosing.go_to(i),
            (CASES, row) => {
                self.cases.click(row);
                let all = self.cases.marked().len() == self.cases.list().len();
                self.draft.cases = match all {
                    true => Vec::new(),
                    false => self.cases.marked().to_vec(),
                };
            }
            (judging::RESULTS, Some(i)) => self.judging.choose(i),
            (TABLE, row) => self.row = row,
            (trusting::INPUTS, row) => self.trusting.click(row),
            (answering::INPUTS, row) => self.trusting.answering.choose(row),
            (relating::RELATIONS, row) => self.relating.choose(row),
            (scattering::INPUTS, row) => self.scattering.choose(row),
            (key, row) => {
                let old = self.draft.varied.clone();
                let varied = &mut self.draft.varied;
                if !self.choosing.click_material(varied, key, row) {
                    return;
                }
                if materials_moved(&old, &self.draft.varied) {
                    self.varied_changed();
                }
            }
        }
        self.read(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        let own = planning::set(&mut self.draft, key, &value)
            || following::set(&mut self.draft, key, &value)
            || self.trusting.set(key, &value)
            || self.scattering.set(&mut self.draft, key, &value);
        if !own {
            let near = self.near();
            let varied_too = !self.judging.set(&mut self.draft, key, &value, near);
            let varied = &mut self.draft.varied;
            if varied_too && !self.choosing.set(varied, &cx.library, key, value) {
                return;
            }
        }
        self.read(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            choosing::REMOVE if self.choosing.at < self.draft.varied.len() => {
                self.draft.varied.remove(self.choosing.at);
                self.choosing.go_to(0);
                self.varied_changed();
                self.read(cx);
            }
            COMPUTE => {
                if self.cases.marked().is_empty() {
                    return Err("err_ana_vary_no_case");
                }
                self.compute_all(cx)?;
            }
            SEARCH => self.search(cx)?,
            trusting::READ => {
                self.trusting.compute();
                self.read(cx);
            }
            FINER => self.look_closer(cx)?,
            judging::DROP_FORMULA => {
                self.judging.drop_formula(&mut self.draft);
                self.read(cx);
            }
            relating::DROP => {
                self.relating.drop_chosen(&mut self.draft);
                self.read(cx);
            }
            scattering::READ | scattering::FIND | scattering::BACK => self.ask_of_parts(cx, key),
            scattering::COMPUTE | scattering::BACK_COMPUTE => self.compute_found(cx, key)?,
            scattering::DROP => {
                self.draft.measured = None;
                self.read(cx);
            }
            SHEET | scattering::MEASURED => {
                let field = match key {
                    SHEET => SHEET,
                    _ => scattering::MEASURED,
                };
                cx.file_request = Some(FileRequest::Text {
                    field,
                    extensions: &["csv", "txt", "tsv"],
                });
            }
            CLEAR => {
                self.varied_changed();
                self.read(cx);
            }
            SAVE => {
                let chosen = &self.judging.chosen;
                let all = table(&self.setting(), &self.draft, chosen, true);
                cx.file_request = Some(all.save(&self.draft.name));
            }
            APPLY => self.give_to_model(cx)?,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NAME => self.draft.name.clone(),
            FOUND => self.found.clone(),
            SHEET_WHY => self.sheet_why.clone(),
            SIZES => self.sizes_text(),
            trusting::TRUST => self.trusting.words(),
            answering::TOLD => self.trusting.answering.told(),
            relating::NEW => String::new(),
            relating::WHY => self.relating.why.clone(),
            planning::TOLD => {
                let wanted = self.wanted.as_ref().map_or(0, Vec::len) + self.left_out;
                planning::told(&self.draft, wanted, lang)
            }
            judging::WORKED_OUT => self.judging.formula_text(&self.setting(), &self.draft),
            judging::WORKED_OUT_WHY => self.judging.why.clone(),
            TOTAL => self.total_text(lang),
            WHY => {
                let row = self.chosen_row();
                row.map_or_else(String::new, |r| refused(&self.setting(), &self.draft, r))
            }
            key => {
                if let Some(own) = self.scattering.text(key) {
                    return own;
                }
                let own = self.choosing.text(&self.setting(), &self.draft, key);
                own.unwrap_or_default()
            }
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let done = match key {
            NAME if text.trim().is_empty() => return Err("err_ana_no_name"),
            NAME => {
                text.trim().clone_into(&mut self.draft.name);
                Ok(())
            }
            choosing::FIND => {
                text.clone_into(&mut self.choosing.find);
                Ok(())
            }
            choosing::LIST => {
                let old = self.draft.varied.clone();
                let varied = &mut self.draft.varied;
                let set = self
                    .choosing
                    .set_list(varied, &cx.library, text, &self.format);
                if materials_moved(&old, &self.draft.varied) {
                    self.varied_changed();
                }
                set
            }
            choosing::FORMULA => (self.choosing).set_formula(&mut self.draft, text, self.lang),
            choosing::MATERIAL_SEARCH => {
                self.choosing.search(&cx.library, text);
                Ok(())
            }
            judging::WORKED_OUT => (self.judging).set_formula(&mut self.draft, text, self.lang),
            SHEET => self.read_sheet(cx, text),
            relating::NEW | scattering::MEASURED => self.read_beside(key, text),
            _ => return Ok(()),
        };
        self.read(cx);
        done
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.draft.varied.is_empty() {
            true => Err("err_ana_vary_none"),
            false => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        self.keep(cx)?;
        Ok(Flow::Finish)
    }
}
