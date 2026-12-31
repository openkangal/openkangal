// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the buttons of a parameter study do (docs/design/parameter-study.md):
//! compute the designs, look for the value at which a limit is reached,
//! compute the chosen design on finer meshes, give it to the model.

use super::planning::plan_refused;
use super::Vary;
use crate::analysis::{Analysis, Goal, NoDesigns, ParameterStudy, VariedValues};
use crate::command::Cx;
use crate::commands::analysis_setup::write;
use crate::design_bench::{lacking, set_own_values};
use crate::i18n::tr;
use crate::parameter_study::inputs::{materials_of, short_name, value_now, value_text};
use crate::parameter_study::listing::one_design;
use crate::parameter_study::search::{Found, Tried};
use crate::parameter_study::{changes, Bench, Setting};
use crate::table::Table;

/// What the progress of reading the courses is called.
const HEAD: &str = "f_ana_scatter_head";

/// Is a case of `study`, or one whose result goes into it, not ready to be
/// computed for the design as it is? One that only waits for others is ready.
fn incomplete(a: &Analysis, study: &ParameterStudy, cx: &Cx) -> bool {
    let cases = a.with_inputs(&a.cases_of(study));
    lacking(a, &cases, &cx.analysis).is_some()
}

impl Vary {
    /// Puts the draft into the tree, as one step.
    pub(super) fn keep(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let own = self.draft.id;
        match next.parameter_studies.iter_mut().find(|p| p.id == own) {
            Some(p) => p.clone_from(&self.draft),
            None => {
                (self.draft.id, self.draft.name) = next.name_new(ParameterStudy::BASE);
                next.parameter_studies.push(self.draft.clone());
            }
        }
        write(cx, next);
        Ok(())
    }

    /// Runs `work` on the designs of the draft, `finer`: on meshes one step
    /// finer. The finished rows are kept in the tree, also when it was
    /// stopped.
    fn compute<T>(
        &mut self,
        cx: &mut Cx,
        finer: bool,
        work: impl FnOnce(&mut Bench) -> T,
    ) -> Result<T, &'static str> {
        if self.draft.varied.is_empty() {
            return Err("err_ana_vary_none");
        }
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        if incomplete(a, &self.draft, cx) {
            return Err("err_ana_incomplete");
        }
        let study = self.draft.clone();
        let mut bench = Bench::new(cx, &study)?;
        if finer {
            bench = bench.on_finer_meshes();
        }
        let out = work(&mut bench);
        self.draft.outcome = Some(bench.finish());
        self.keep(cx)?;
        self.read(cx);
        Ok(out)
    }

    /// The best design is chosen when there is an order.
    pub(super) fn compute_all(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let wanted = self.draft.wanted(a);
        let wanted = wanted.map_err(|e| match e {
            NoDesigns::Formula(_) => "err_ana_vary_formula",
            NoDesigns::Plan(e) => plan_refused(e),
        })?;
        if wanted.len() > ParameterStudy::MOST_DESIGNS {
            return Err("err_ana_vary_many");
        }
        let finished = self.compute(cx, false, |bench| bench.compute_all(&wanted))?;
        let best = self.signs.iter().position(|s| s.0 == Some(1));
        if best.is_some() {
            self.row = best;
            self.read(cx);
        }
        match finished {
            true => Ok(()),
            false => Err("err_ana_stopped"),
        }
    }

    /// How many parts fail, which design stays good or what the unknown inputs
    /// are: read from the courses, nothing is computed.
    pub(super) fn ask_of_parts(&mut self, cx: &Cx, key: &str) {
        crate::progress::computing(&cx.doc.state.name, tr(self.lang, HEAD));
        let setting = Setting {
            analysis: &self.analysis,
            lang: self.lang,
            format: &self.format,
        };
        let (draft, shown) = (&self.draft, &self.judging.chosen);
        (self.scattering).press(key, &setting, draft, shown, self.row, &self.trusting);
        self.read(cx);
    }

    /// Computes the designs that were found from the courses: they become
    /// rows of the table, and the first of them is chosen.
    pub(super) fn compute_found(&mut self, cx: &mut Cx, key: &str) -> Result<(), &'static str> {
        let wanted = self.scattering.designs(key);
        let first = wanted.first().ok_or("err_ana_vary_no_row")?.clone();
        let finished = self.compute(cx, false, |bench| bench.compute_all(&wanted))?;
        let at = self.rows_of_table().iter().position(|r| r.values == first);
        self.choose_design(at);
        self.read(cx);
        match finished {
            true => Ok(()),
            false => Err("err_ana_stopped"),
        }
    }

    /// A relation that was typed, or a table that was measured.
    pub(super) fn read_beside(&mut self, key: &str, text: &str) -> Result<(), &'static str> {
        let setting = Setting {
            analysis: &self.analysis,
            lang: self.lang,
            format: &self.format,
        };
        match key {
            super::relating::NEW => self.relating.add(&setting, &mut self.draft, text),
            _ => (self.scattering).read_measured(&setting, &mut self.draft, text),
        }
    }

    /// The design of row `row` of the table is chosen.
    pub(super) fn choose_design(&mut self, row: Option<usize>) {
        self.row = row;
        self.one = match row {
            Some(row) => one_design(&self.setting(), &self.draft, row),
            None => Table::default(),
        };
    }

    /// The chosen design once more on finer meshes.
    pub(super) fn look_closer(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let row = self.row.ok_or("err_ana_vary_no_row")?;
        if !self.holds {
            return Err("ana_vary_out_of_date");
        }
        match self.compute(cx, true, |bench| bench.look_closer(row))? {
            true => Ok(()),
            false => Err("err_ana_stopped"),
        }
    }

    /// Looks for the limit of the chosen result over the chosen parameter,
    /// the others as the design has them.
    pub(super) fn search(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let goal = self.draft.limit_of(&self.judging.chosen).cloned();
        let goal = goal.ok_or("err_ana_vary_no_limit")?;
        let at = self.choosing.at;
        let chosen = self.draft.varied.get(at).ok_or("err_ana_vary_none")?;
        let is_range = !matches!(
            chosen.values,
            VariedValues::Materials(_) | VariedValues::Formula(_)
        );
        if !is_range {
            return Err("err_ana_vary_no_range");
        }
        let values = chosen.values.all(chosen.kind);
        let ends = [
            values.iter().copied().reduce(f64::min),
            values.iter().copied().reduce(f64::max),
        ];
        let [Some(from), Some(to)] = ends else {
            return Err("err_ana_vary_values");
        };
        if from == to {
            return Err("err_ana_vary_one_value");
        }
        let source = self.source.as_ref().ok_or("err_ana_incomplete")?;
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let mut design: Vec<f64> = Vec::new();
        for v in &self.draft.varied {
            let gone = match &v.values {
                VariedValues::Materials(_) => "err_ana_vary_material_now",
                _ => "err_ana_vary_gone",
            };
            design.push(value_now(a, source, v).ok_or(gone)?);
        }
        let find = |bench: &mut Bench| bench.find(&goal, at, [from, to], &design);
        let found = self.compute(cx, false, find)?;
        self.found = self.found_words(&goal, &found);
        if let Found::Between { keeps, .. } = &found {
            let mut rows = self.rows_of_table().iter();
            let row = rows.position(|r| r.values.get(at) == Some(&keeps.value));
            self.row = row;
            self.read(cx);
        }
        if found == Found::Stopped {
            return Err("err_ana_stopped");
        }
        Ok(())
    }

    fn found_words(&self, goal: &Goal, found: &Found) -> String {
        let (f, lang, a) = (&self.format, self.lang, &self.analysis);
        let Some(v) = self.draft.varied.get(self.choosing.at) else {
            return String::new();
        };
        let name = short_name(v);
        let value = |x: f64| value_text(a, v, x, f);
        let quantity = a.measures(&self.draft, &goal.result);
        let result = |x: f64| f.result(quantity, x);
        let fill = |key: &str, parts: &[String]| {
            let with = |text: String, part: &String| text.replacen("{}", part, 1);
            parts.iter().fold(tr(lang, key).to_owned(), with)
        };
        let pair = |t: &Tried| [value(t.value), result(t.result)];
        match found {
            Found::Between { keeps, breaks } => {
                let [a, b] = pair(keeps);
                let [c, d] = pair(breaks);
                fill("ana_vary_found_at", &[name, a, b, c, d])
            }
            Found::Never { all_keep, nearest } => {
                let key = match all_keep {
                    true => "ana_found_all",
                    false => "ana_found_none",
                };
                let [a, b] = pair(nearest);
                fill(key, &[a, b])
            }
            Found::Failed { value: at, why } => {
                fill("ana_found_failed", &[value(*at), why.clone()])
            }
            Found::NoResult => tr(lang, "ana_found_no_result").to_owned(),
            Found::Stopped => tr(lang, "err_ana_stopped").to_owned(),
        }
    }

    /// Gives the values of the chosen design to the analysis and to the
    /// documents of the design.
    pub(super) fn give_to_model(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let row = self.chosen_row().ok_or("err_ana_vary_no_row")?;
        let mut all = changes(&self.draft.varied, &row.values);
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let set = set_own_values(&mut next, &all, &materials_of(&self.draft));
        set.map_err(|_| "err_ana_vary_connection")?;
        if all.iter().any(|c| c.document.is_empty()) {
            write(cx, next);
        }
        all.retain(|c| !c.document.is_empty());
        cx.analysis.design_changes = all;
        Ok(())
    }
}
