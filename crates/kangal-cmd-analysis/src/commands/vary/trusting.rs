// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that say which input matters for the chosen
//! result, whether the designs can be believed, and the result over the
//! inputs (docs/design/parameter-study.md, "What matters", "Answers").

use super::answering::Answering;
use crate::analysis::{DesignResult, ParameterStudy};
use crate::command::{Chart, Dot, Field, FieldValue, ListRow, RowSign};
use crate::parameter_study::answers::together;
use crate::parameter_study::inputs::short_name;
use crate::parameter_study::matters::{can_count, Matters, Runs};
use crate::parameter_study::Setting;
use crate::table::{text_row, Table};
use kangal_optimize::Fit;

const HEAD: &str = "f_ana_matters_head";
const FIT: &str = "f_ana_matters_fit";
const FITS_AS: &[&str] = &[
    "ana_fit_smooth",
    "ana_fit_straight",
    "ana_fit_square",
    "ana_fit_best",
];
/// In the same order; none: the one that foretells best.
const FITS: [Option<Fit>; 4] = [
    Some(Fit::Smooth),
    Some(Fit::Straight),
    Some(Fit::Square),
    None,
];
const OUT: &str = "f_ana_matters_out";
const MOST_OUT: i64 = 20;
pub(super) const INPUTS: &str = "f_ana_matters_inputs";
pub(super) const READ: &str = "f_ana_matters_read";
pub(super) const TRUST: &str = "f_ana_matters_trust";
const SHOW: &str = "f_ana_matters_show";
const SHOW_AS: &[&str] = &[
    "ana_matters_show_shares",
    "ana_matters_show_courses",
    "ana_matters_show_foretold",
    "ana_answer_show_curve",
    "ana_answer_show_cloud",
    "ana_answer_show_together",
];
/// Their places from the curve on.
const CURVE: usize = 3;
const CLOUD: usize = 4;
pub(super) const TABLE: &str = "f_ana_matters_table";
pub(super) const CHART: &str = "f_ana_matters_chart";
/// Fewer designs say nothing of what matters.
const LEAST: usize = 3;

#[derive(Default)]
pub(super) struct Trusting {
    pub(super) fit: Option<Fit>,
    /// Designs left out at once, less one.
    more_out: usize,
    /// The inputs that do not count, by their places among those varied.
    pub(super) left_out: Vec<usize>,
    /// Which of the inputs the list shows: places among those varied.
    offered: Vec<usize>,
    names: Vec<String>,
    /// The designs with the chosen result as they are now.
    runs: Runs,
    made: Option<Matters>,
    show: usize,
    pub(super) answering: Answering,
    words: String,
    table: Table,
    chart: Chart,
}

impl Trusting {
    pub(super) fn out(&self) -> usize {
        self.more_out + 1
    }

    /// Other parameters are varied: what was left out means others now.
    pub(super) fn forget(&mut self) {
        self.left_out.clear();
        self.made = None;
    }

    /// Brings what is shown up to date. What was read of other designs or for
    /// another result goes.
    /// `row` is the design that is chosen.
    pub(super) fn read(
        &mut self,
        setting: &Setting,
        study: &ParameterStudy,
        of: &DesignResult,
        row: Option<usize>,
    ) {
        self.offered = (0..study.varied.len())
            .filter(|i| can_count(study, *i))
            .collect();
        self.names = (self.offered.iter())
            .map(|i| short_name(&study.varied[*i]))
            .collect();
        self.runs = Runs::of(setting, study, of, &self.left_out);
        let (fit, out) = (self.fit, self.out());
        self.made = (self.made.take()).filter(|m| m.is_of(&self.runs, fit, out));
        let Some(made) = &self.made else {
            (self.table, self.chart) = (Table::default(), Chart::default());
            self.words.clear();
            self.answering.clear();
            return;
        };
        self.answering.read(setting, study, of, made, row);
        self.words = made.words(setting);
        (self.table, self.chart) = match self.show {
            0 => (made.shares_table(setting), made.bars(setting)),
            1 => (Table::default(), made.courses(setting, study, of)),
            2 => (
                made.foretold_table(setting, study, of),
                made.foretold_chart(setting, study, of),
            ),
            CURVE => (Table::default(), self.answering.curves.clone()),
            CLOUD => (Table::default(), self.answering.cloud.clone()),
            _ => (together(setting, study, of, &made.runs), Chart::default()),
        };
    }

    /// Fits the designs; [`Trusting::read`] then shows what they say.
    pub(super) fn compute(&mut self) {
        let made = Matters::read(self.runs.clone(), self.fit, self.out());
        if !made.has_shares() && made.is_fitted() && self.show == 0 {
            // Nothing is ranked by a fit that is not believed: show why.
            self.show = 2;
        }
        self.made = Some(made);
    }

    pub(super) fn push_rows(&self, out: &mut Vec<Field>) {
        if self.runs.count() < LEAST {
            return;
        }
        let mut push = |key, value| out.push(Field { key, value });
        push(HEAD, FieldValue::Heading);
        let selected = FITS.iter().position(|f| *f == self.fit).unwrap_or(0);
        let options = FITS_AS;
        push(FIT, FieldValue::Choice { options, selected });
        let (min, max) = (1, MOST_OUT);
        let value = self.out() as i64;
        push(OUT, FieldValue::Integer { value, min, max });
        if self.offered.len() > 1 {
            let (rows, selected) = (self.offered.len(), None);
            push(INPUTS, FieldValue::List { rows, selected });
        }
        push(READ, FieldValue::Button { enabled: true });
        let Some(made) = &self.made else { return };
        push(TRUST, FieldValue::Text);
        let (options, selected) = (SHOW_AS, self.show);
        push(SHOW, FieldValue::Choice { options, selected });
        if matches!(self.show, CURVE | CLOUD) {
            self.answering
                .push_rows(&made.runs, self.show == CURVE, out);
        }
        let mut push = |key, value| out.push(Field { key, value });
        if !self.table.rows.is_empty() {
            let (rows, selected) = (self.table.rows.len(), None);
            push(TABLE, FieldValue::List { rows, selected });
        }
        if !self.chart.series.is_empty() {
            push(CHART, FieldValue::Chart);
        }
    }

    /// False when `key` is no row of these.
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (FIT, FieldValue::Choice { selected, .. }) => {
                self.fit = FITS.get(*selected).copied().unwrap_or_default();
            }
            (OUT, FieldValue::Integer { value, .. }) => {
                self.more_out = ((*value).clamp(1, MOST_OUT) - 1) as usize;
            }
            (SHOW, FieldValue::Choice { selected, .. }) => {
                self.show = (*selected).min(SHOW_AS.len() - 1);
            }
            _ => return self.answering.set(key, value),
        }
        true
    }

    /// The points of the chart that can be clicked, while they are shown.
    pub(super) fn dots(&self) -> Vec<Dot> {
        match self.show {
            CLOUD if self.made.is_some() => self.answering.dots.clone(),
            _ => Vec::new(),
        }
    }

    /// Row `row` of the inputs was clicked: it counts, or no longer.
    pub(super) fn click(&mut self, row: Option<usize>) {
        let Some(i) = row.and_then(|r| self.offered.get(r)) else {
            return;
        };
        match self.left_out.iter().position(|l| l == i) {
            Some(at) => {
                self.left_out.remove(at);
            }
            None => self.left_out.push(*i),
        }
    }

    pub(super) fn sign(&self, row: usize) -> Option<RowSign> {
        let i = self.offered.get(row)?;
        (!self.left_out.contains(i)).then_some(RowSign::Chosen)
    }

    pub(super) fn words(&self) -> String {
        self.words.clone()
    }

    pub(super) fn chart(&self) -> Chart {
        self.chart.clone()
    }

    pub(super) fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            INPUTS => self.names.iter().cloned().map(text_row).collect(),
            _ => self.table.list(),
        }
    }

    pub(super) fn columns(&self) -> Vec<String> {
        self.table.heads.clone()
    }
}
