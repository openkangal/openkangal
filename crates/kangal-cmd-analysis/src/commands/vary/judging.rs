// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that say what its designs are judged by:
//! the list of the results, the limit of the chosen one and how much it
//! counts in the order of the designs, and results worked out by formulas.

use crate::analysis::{
    DesignResult, Formula, Goal, LimitSide, ParameterStudy, ResultFormula, Wish,
};
use crate::command::{Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};
use crate::parameter_study::results::{offered, read_name, reads, Offered};
use crate::parameter_study::Setting;
use crate::table::text_row;
use crate::units::{NumberFormat, Quantity};

pub(super) const RESULTS: &str = "f_ana_vary_results";
const SIDE: &str = "f_ana_vary_side";
pub(super) const LIMIT: &str = "f_ana_vary_limit";
const BETTER: &str = "f_ana_vary_better";
const WEIGHT: &str = "f_ana_vary_weight";
pub(super) const WORKED_OUT: &str = "f_ana_vary_worked_out";
pub(super) const WORKED_OUT_WHY: &str = "f_ana_vary_worked_out_why";
pub(super) const DROP_FORMULA: &str = "f_ana_vary_drop_formula";
const SIDES: &[&str] = &["ana_vary_no_limit", "ana_vary_at_most", "ana_vary_at_least"];
const BETTER_AS: &[&str] = &[
    "ana_vary_counts_not",
    "ana_vary_least_best",
    "ana_vary_most_best",
];

#[derive(Default)]
pub(super) struct Judging {
    all: Vec<Offered>,
    /// The result that is chosen: the rows below the list are about it, and
    /// the chart shows it.
    pub(super) chosen: DesignResult,
    /// Why the formula typed last cannot be, in words.
    pub(super) why: String,
}

impl Judging {
    pub(super) fn read(&mut self, setting: &Setting, study: &ParameterStudy) {
        self.all = offered(setting, study);
        if self.own().is_none() {
            let first = self.all.first().map(|o| o.result.clone());
            self.chosen = first.unwrap_or_default();
        }
    }

    pub(super) fn own(&self) -> Option<&Offered> {
        self.all.iter().find(|o| o.result == self.chosen)
    }

    pub(super) fn quantity(&self) -> Quantity {
        self.own().map_or(Quantity::Real, |o| o.quantity)
    }

    fn wish<'s>(&self, study: &'s ParameterStudy) -> Option<&'s Wish> {
        study.order.iter().find(|w| w.result == self.chosen)
    }

    pub(super) fn push_rows(&self, study: &ParameterStudy, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let rows = self.all.len();
        let selected = self.all.iter().position(|o| o.result == self.chosen);
        push(RESULTS, FieldValue::List { rows, selected });
        let limit = study.limit_of(&self.chosen);
        let selected = limit.map_or(0, |g| if g.is_least() { 2 } else { 1 });
        let options = SIDES;
        push(SIDE, FieldValue::Choice { options, selected });
        if let Some(goal) = limit {
            push(LIMIT, FieldValue::Number(goal.limit));
        }
        let wish = self.wish(study);
        let selected = wish.map_or(0, |w| if w.largest { 2 } else { 1 });
        let options = BETTER_AS;
        push(BETTER, FieldValue::Choice { options, selected });
        if let Some(w) = wish.filter(|_| study.order.len() > 1) {
            push(WEIGHT, FieldValue::Number(w.weight));
        }
        push(WORKED_OUT, FieldValue::Edit);
        if !self.why.is_empty() {
            push(WORKED_OUT_WHY, FieldValue::Text);
        }
        if matches!(self.chosen, DesignResult::Formula(_)) {
            push(DROP_FORMULA, FieldValue::Button { enabled: true });
        }
    }

    pub(super) fn rows(
        &self,
        study: &ParameterStudy,
        f: &NumberFormat,
        lang: Lang,
    ) -> Vec<ListRow> {
        let row = |o: &Offered| {
            let limit = study.limit_of(&o.result).map(|g| {
                let side = SIDES[if g.is_least() { 2 } else { 1 }];
                format!("{} {}", tr(lang, side), f.result(o.quantity, g.limit))
            });
            let own = study.order.iter().find(|w| w.result == o.result);
            let counts = own.map(|w| {
                let better = tr(lang, BETTER_AS[if w.largest { 2 } else { 1 }]);
                match study.order.len() {
                    1 => better.to_owned(),
                    _ => format!("{better} \u{d7} {}", f.number(Quantity::Real, w.weight)),
                }
            });
            let cells = [limit, counts].map(|c| c.unwrap_or_else(|| "-".to_owned()));
            text_row(format!("{}\t{}\t{}", o.name, cells[0], cells[1]))
        };
        self.all.iter().map(row).collect()
    }

    pub(super) fn columns(lang: Lang) -> Vec<String> {
        let heads = ["ana_col_result", "ana_design_limit", "ana_col_better"];
        heads.iter().map(|h| tr(lang, h).to_owned()).collect()
    }

    pub(super) fn choose(&mut self, row: usize) {
        if let Some(o) = self.all.get(row) {
            self.chosen = o.result.clone();
        }
    }

    /// A limit that is likely meant: `near` is a value some design has.
    fn proposed(&self, near: Option<f64>) -> f64 {
        match self.chosen {
            DesignResult::Safety => 1.5,
            _ => near.unwrap_or(1.0),
        }
    }

    /// False when `key` is no row of these. `near` is a value of the chosen
    /// result some design has.
    pub(super) fn set(
        &self,
        study: &mut ParameterStudy,
        key: &str,
        value: &FieldValue,
        near: Option<f64>,
    ) -> bool {
        let old = study.limit_of(&self.chosen).cloned();
        match (key, value) {
            (SIDE, FieldValue::Choice { selected: 0, .. }) => study.drop_limit(&self.chosen),
            (SIDE, FieldValue::Choice { selected, .. }) => {
                let side = match selected {
                    1 => LimitSide::AtMost,
                    _ => LimitSide::AtLeast,
                };
                study.set_limit(Goal {
                    result: self.chosen.clone(),
                    limit: old.map_or_else(|| self.proposed(near), |g| g.limit),
                    side: Some(side),
                });
            }
            (LIMIT, FieldValue::Number(limit)) if limit.is_finite() => {
                study.set_limit(Goal {
                    result: self.chosen.clone(),
                    limit: *limit,
                    side: old.and_then(|g| g.side),
                });
            }
            (BETTER, FieldValue::Choice { selected, .. }) => {
                let at = study.order.iter().position(|w| w.result == self.chosen);
                let weight = at.map_or(1.0, |i| study.order.remove(i).weight);
                if *selected > 0 {
                    let wish = Wish {
                        result: self.chosen.clone(),
                        largest: *selected == 2,
                        weight,
                    };
                    let at = at.unwrap_or(study.order.len());
                    study.order.insert(at, wish);
                }
            }
            (WEIGHT, FieldValue::Number(v)) if v.is_finite() && *v >= 0.0 => {
                let mut all = study.order.iter_mut();
                if let Some(w) = all.find(|w| w.result == self.chosen) {
                    w.weight = *v;
                }
            }
            _ => return false,
        }
        true
    }

    /// `Stiffness = 100 N / Displacement` as the chosen formula has it.
    pub(super) fn formula_text(&self, setting: &Setting, study: &ParameterStudy) -> String {
        let DesignResult::Formula(id) = &self.chosen else {
            return String::new();
        };
        let own = study.formulas.iter().find(|f| f.id == *id);
        own.map_or_else(String::new, |f| {
            let name = |r: &_| read_name(setting, study, r);
            format!("{} = {}", f.name, f.formula.shown(&name))
        })
    }

    /// Takes `name = formula` as a result: a new one, or in place of that of
    /// the same name. It is chosen then.
    pub(super) fn set_formula(
        &mut self,
        study: &mut ParameterStudy,
        text: &str,
        lang: Lang,
    ) -> Result<(), &'static str> {
        const WRONG: &str = "err_ana_vary_formula";
        self.why.clear();
        let Some((name, text)) = text.split_once('=') else {
            tr(lang, "ana_vary_formula_form").clone_into(&mut self.why);
            return Err(WRONG);
        };
        let name = name.trim();
        let find = |name: &str| reads(study, &self.all, name);
        let formula = match Formula::read(text, &find) {
            _ if name.is_empty() => {
                tr(lang, "ana_vary_formula_form").clone_into(&mut self.why);
                return Err(WRONG);
            }
            Ok(formula) => formula,
            Err(why) => {
                self.why = why.text(lang);
                return Err(WRONG);
            }
        };
        let id = match study.formulas.iter_mut().find(|f| f.name == name) {
            Some(own) => {
                own.formula = formula;
                own.id
            }
            None => {
                let id = study.formulas.iter().map(|f| f.id).max().unwrap_or(0) + 1;
                study.formulas.push(ResultFormula {
                    id,
                    name: name.to_owned(),
                    formula,
                });
                id
            }
        };
        self.chosen = DesignResult::Formula(id);
        Ok(())
    }

    /// Takes the chosen formula out, with what is asked of it.
    pub(super) fn drop_formula(&mut self, study: &mut ParameterStudy) {
        if let DesignResult::Formula(id) = self.chosen {
            study.drop_limit(&self.chosen);
            study.order.retain(|w| w.result != self.chosen);
            study.formulas.retain(|f| f.id != id);
            self.chosen = DesignResult::default();
        }
    }
}
