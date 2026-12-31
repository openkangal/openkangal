// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that put its inputs somewhere and show the
//! result over them (docs/design/parameter-study.md, "Answers").

use crate::analysis::{DesignResult, ParameterStudy};
use crate::command::{Chart, Dot, Field, FieldValue, ListRow, Unit};
use crate::i18n::{tr, Lang};
use crate::parameter_study::answers::{cloud, Way};
use crate::parameter_study::matters::{Matters, Runs};
use crate::parameter_study::Setting;
use crate::table::text_row;
use crate::units::Quantity;

pub(super) const INPUTS: &str = "f_ana_answer_inputs";
const ROLE: &str = "f_ana_answer_role";
const ROLES: &[&str] = &["ana_answer_held", "ana_answer_along", "ana_answer_across"];
const AT: &str = "f_ana_answer_at";
pub(super) const TOLD: &str = "f_ana_answer_told";

#[derive(Default)]
pub(super) struct Answering {
    way: Way,
    /// The input whose place the rows below the list change.
    chosen: usize,
    rows: Vec<String>,
    /// What it measures.
    quantity: Option<Quantity>,
    /// Its range has whole numbers or materials only.
    is_whole: bool,
    told: String,
    pub(super) curves: Chart,
    pub(super) cloud: Chart,
    pub(super) dots: Vec<Dot>,
    /// Which row of the table each of the dots is.
    of_dots: Vec<usize>,
}

impl Answering {
    pub(super) fn clear(&mut self) {
        self.dots.clear();
        self.of_dots.clear();
        self.rows.clear();
        self.told.clear();
    }

    pub(super) fn read(
        &mut self,
        setting: &Setting,
        study: &ParameterStudy,
        of: &DesignResult,
        made: &Matters,
        row: Option<usize>,
    ) {
        let runs = &made.runs;
        self.way = std::mem::take(&mut self.way).fitted(runs);
        self.chosen = self.chosen.min(self.way.at.len().saturating_sub(1));
        let role = |n: usize| {
            let role = match n {
                n if n == self.way.along => 1,
                n if self.way.across == Some(n) => 2,
                _ => 0,
            };
            tr(setting.lang, ROLES[role])
        };
        let line = |(n, at): (usize, &f64)| {
            let name = runs.variable(n).map_or("", |v| v.name.as_str());
            let place = runs.place_text(setting, study, n, *at);
            format!("{name}\t{place}\t{}", role(n))
        };
        self.rows = self.way.at.iter().enumerate().map(line).collect();
        let v = runs.varied(self.chosen).and_then(|i| study.varied.get(i));
        let variable = runs.variable(self.chosen);
        self.is_whole = variable.is_some_and(|v| v.step.is_some());
        let is_number = variable.is_some_and(|v| v.choices().is_none());
        let v = v.filter(|_| is_number);
        self.quantity = v.map(|v| setting.analysis.quantity_of(v));
        self.told = made.told_at(setting, study, of, &self.way);
        self.curves = made.curves(setting, study, of, &self.way);
        (self.cloud, self.dots, self.of_dots) =
            cloud(setting, study, of, runs, self.way.along, row);
    }

    /// With the places of the inputs only when `is_curve`: a cloud has none.
    pub(super) fn push_rows(&self, runs: &Runs, is_curve: bool, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let (rows, selected) = (self.rows.len(), Some(self.chosen));
        push(INPUTS, FieldValue::List { rows, selected });
        let Some(v) = runs.variable(self.chosen) else {
            return;
        };
        let selected = match self.chosen {
            n if n == self.way.along => 1,
            n if self.way.across == Some(n) => 2,
            _ => 0,
        };
        let options = ROLES;
        push(ROLE, FieldValue::Choice { options, selected });
        if is_curve {
            let slider = FieldValue::Slider {
                value: self.way.at[self.chosen],
                min: v.low,
                max: v.high,
                unit: match self.quantity.unwrap_or(Quantity::Real) {
                    Quantity::Length => Unit::Length,
                    Quantity::Angle => Unit::Angle,
                    other => Unit::Of(other),
                },
            };
            push(AT, slider);
            push(TOLD, FieldValue::Text);
        }
    }

    /// False when `key` is no row of these.
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (ROLE, FieldValue::Choice { selected, .. }) => {
                let own = self.chosen;
                match selected {
                    1 => {
                        // The two change places.
                        if self.way.across == Some(own) {
                            self.way.across = Some(self.way.along);
                        }
                        self.way.along = own;
                    }
                    2 if own != self.way.along => self.way.across = Some(own),
                    0 if self.way.across == Some(own) => self.way.across = None,
                    _ => {}
                }
            }
            (AT, FieldValue::Slider { value, .. } | FieldValue::Number(value)) => {
                if let Some(at) = self.way.at.get_mut(self.chosen) {
                    *at = match self.is_whole {
                        true => value.round(),
                        false => *value,
                    };
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn choose(&mut self, row: Option<usize>) {
        self.chosen = row.unwrap_or(self.chosen);
    }

    /// The row of the table point `at` of the cloud is.
    pub(super) fn row_of(&self, at: usize) -> Option<usize> {
        self.of_dots.get(at).copied()
    }

    pub(super) fn list(&self) -> Vec<ListRow> {
        self.rows.iter().cloned().map(text_row).collect()
    }

    pub(super) fn columns(lang: Lang) -> Vec<String> {
        let heads = [
            "ana_col_parameter",
            "ana_col_answer_at",
            "ana_col_answer_role",
        ];
        heads.iter().map(|h| tr(lang, h).to_owned()).collect()
    }

    pub(super) fn told(&self) -> String {
        self.told.clone()
    }
}
