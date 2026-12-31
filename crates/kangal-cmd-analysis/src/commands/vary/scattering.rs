// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that say how its inputs scatter, how many
//! parts then fail, and which design stays good; and those of the values
//! measured on real parts, from which unknown inputs are found back (docs/
//! design/parameter-study.md, "Scatter", "Found back").

use super::trusting::Trusting;
use crate::analysis::{DesignResult, ParameterStudy, ScatterKind};
use crate::command::{Chart, Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};
use crate::parameter_study::inputs::short_name;
use crate::parameter_study::measured::{self, Found};
use crate::parameter_study::scattering::{robust, share, Asked, Told};
use crate::parameter_study::{difference, Setting};
use crate::table::{text_row, Table};
use crate::units::Quantity;

const HEAD: &str = "f_ana_scatter_head";
pub(super) const INPUTS: &str = "f_ana_scatter_inputs";
const KIND: &str = "f_ana_scatter_kind";
/// None, then in the order of `ScatterKind::ALL`.
const KINDS: &[&str] = &[
    "ana_scatter_none",
    "ana_scatter_even",
    "ana_scatter_normal",
    "ana_scatter_skewed",
    "ana_scatter_weakest",
];
pub(super) const WIDE: &str = "f_ana_scatter_wide";
const SHAPE: &str = "f_ana_scatter_shape";
const PARTS: &str = "f_ana_scatter_parts";
pub(super) const READ: &str = "f_ana_scatter_read";
pub(super) const TOLD: &str = "f_ana_scatter_told";
pub(super) const CHART: &str = "f_ana_scatter_chart";
const SPREADS: &str = "f_ana_robust_spreads";
const FAILING: &str = "f_ana_robust_failing";
pub(super) const FIND: &str = "f_ana_robust_find";
pub(super) const FOUND: &str = "f_ana_robust_told";
pub(super) const COMPUTE: &str = "f_ana_robust_compute";
const MEASURED_HEAD: &str = "f_ana_measured_head";
pub(super) const MEASURED: &str = "f_ana_measured_file";
pub(super) const MEASURED_TOLD: &str = "f_ana_measured_told";
pub(super) const DROP: &str = "f_ana_measured_drop";
pub(super) const BACK: &str = "f_ana_measured_find";
pub(super) const BACK_TOLD: &str = "f_ana_measured_found";
pub(super) const BACK_TABLE: &str = "f_ana_measured_table";
pub(super) const BACK_CHART: &str = "f_ana_measured_chart";
pub(super) const BACK_COMPUTE: &str = "f_ana_measured_compute";

const MOST_PARTS: i64 = 1_000_000;
/// A new scatter: this part of the value, or this shape.
const USUAL_PART: f64 = 0.02;
const USUAL_SHAPE: f64 = 10.0;
/// Fewer designs say nothing.
const LEAST: usize = 3;

pub(super) struct Scattering {
    /// Which of the inputs that can scatter is changed.
    chosen: usize,
    /// The inputs that can scatter, by their places among those varied.
    offered: Vec<usize>,
    rows: Vec<String>,
    quantity: Quantity,
    parts: usize,
    spreads: f64,
    /// Percent of the parts.
    failing: f64,
    told: Option<Told>,
    robust: String,
    /// The design found last, to compute.
    design: Option<Vec<f64>>,
    measured: String,
    /// Why the table read last cannot be, in words.
    why: String,
    back: Option<Found>,
    /// The results are those of designs that hold.
    has_designs: bool,
    /// For which study the answers were found, and how it was asked.
    of: Option<(ParameterStudy, DesignResult, Asked)>,
}

impl Default for Scattering {
    fn default() -> Scattering {
        Scattering {
            chosen: 0,
            offered: Vec::new(),
            rows: Vec::new(),
            quantity: Quantity::Real,
            parts: 20_000,
            spreads: 1.0,
            failing: 1.0,
            told: None,
            robust: String::new(),
            design: None,
            measured: String::new(),
            why: String::new(),
            back: None,
            has_designs: false,
            of: None,
        }
    }
}

/// The design the answers are about: the one chosen in the table, else the
/// best, else the one in the middle of the table.
fn design_of(setting: &Setting, study: &ParameterStudy, row: Option<usize>) -> Option<Vec<f64>> {
    let rows = &study.outcome.as_ref()?.rows;
    let places = setting.analysis.places(study);
    let best = places.iter().position(|p| *p == Some(1));
    let at = row.or(best).unwrap_or(rows.len() / 2);
    rows.get(at).map(|r| r.values.clone())
}

fn or_why(out: Result<Told, String>) -> Told {
    out.unwrap_or_else(|words| Told {
        words,
        ..Told::default()
    })
}

impl Scattering {
    fn asked(&self, trusting: &Trusting) -> Asked {
        Asked {
            fit: trusting.fit,
            out: trusting.out(),
            left_out: trusting.left_out.clone(),
            parts: self.parts,
            spreads: self.spreads,
            failing: 0.01 * self.failing,
        }
    }

    /// What was found is of other values, or of another result.
    fn forget(&mut self) {
        self.told = None;
        self.robust.clear();
        self.design = None;
        self.back = None;
    }

    pub(super) fn read(
        &mut self,
        setting: &Setting,
        study: &ParameterStudy,
        of: &DesignResult,
        trusting: &Trusting,
    ) {
        let asked = self.asked(trusting);
        let own = self.of.as_ref();
        if !own.is_some_and(|(s, r, a)| s == study && r == of && *a == asked) {
            self.forget();
            self.of = Some((study.clone(), of.clone(), asked));
        }
        self.has_designs = (study.outcome.as_ref()).is_some_and(|t| t.rows.len() >= LEAST);
        self.offered = (study.varied.iter().enumerate())
            .filter(|(_, v)| v.can_scatter())
            .map(|(i, _)| i)
            .collect();
        self.chosen = self.chosen.min(self.offered.len().saturating_sub(1));
        let (f, a) = (setting.format, setting.analysis);
        let row = |i: &usize| {
            let v = &study.varied[*i];
            let text = match study.scatter_of(v) {
                None => "-".to_owned(),
                Some(s) => {
                    let kind = ScatterKind::ALL.iter().position(|k| *k == s.kind);
                    let kind = tr(setting.lang, KINDS[kind.map_or(0, |k| k + 1)]);
                    let q = a.quantity_of(v);
                    let wide = match s.kind {
                        ScatterKind::WeakestLink => f.number(Quantity::Real, s.wide),
                        _ => f.result(difference(q), s.wide),
                    };
                    format!("{kind} {wide}")
                }
            };
            format!("{}\t{text}", short_name(v))
        };
        self.rows = self.offered.iter().map(row).collect();
        let own = self.offered.get(self.chosen).map(|i| &study.varied[*i]);
        self.quantity = own.map_or(Quantity::Real, |v| a.quantity_of(v));
        self.measured = (study.measured.as_ref())
            .map_or_else(String::new, |m| measured::told(setting, study, m));
    }

    /// What the width of a scatter is typed in.
    pub(super) fn quantity(&self) -> Quantity {
        difference(self.quantity)
    }

    pub(super) fn push_rows(&self, study: &ParameterStudy, out: &mut Vec<Field>) {
        if !self.has_designs {
            return;
        }
        let mut push = |key, value| out.push(Field { key, value });
        let own = self.offered.get(self.chosen).map(|i| &study.varied[*i]);
        if let Some(v) = own {
            push(HEAD, FieldValue::Heading);
            let (rows, selected) = (self.rows.len(), Some(self.chosen));
            push(INPUTS, FieldValue::List { rows, selected });
            let scatter = study.scatter_of(v);
            let kind = scatter.and_then(|s| ScatterKind::ALL.iter().position(|k| *k == s.kind));
            let (options, selected) = (KINDS, kind.map_or(0, |k| k + 1));
            push(KIND, FieldValue::Choice { options, selected });
            if let Some(s) = scatter {
                let key = match s.kind {
                    ScatterKind::WeakestLink => SHAPE,
                    _ => WIDE,
                };
                push(key, FieldValue::Number(s.wide));
            }
            let enabled = !study.scatter.is_empty();
            if enabled {
                let (value, min, max) = (self.parts as i64, 100, MOST_PARTS);
                push(PARTS, FieldValue::Integer { value, min, max });
            }
            push(READ, FieldValue::Button { enabled });
            if let Some(told) = &self.told {
                push(TOLD, FieldValue::Text);
                if !told.chart.series.is_empty() {
                    push(CHART, FieldValue::Chart);
                }
            }
            if enabled {
                push(SPREADS, FieldValue::Number(self.spreads));
                push(FAILING, FieldValue::Number(self.failing));
            }
            push(FIND, FieldValue::Button { enabled });
            if !self.robust.is_empty() {
                push(FOUND, FieldValue::Text);
            }
            if self.design.is_some() {
                push(COMPUTE, FieldValue::Button { enabled: true });
            }
        }
        push(MEASURED_HEAD, FieldValue::Heading);
        push(MEASURED, FieldValue::Button { enabled: true });
        if !(self.measured.is_empty() && self.why.is_empty()) {
            push(MEASURED_TOLD, FieldValue::Text);
        }
        if study.measured.is_none() {
            return;
        }
        push(DROP, FieldValue::Button { enabled: true });
        push(BACK, FieldValue::Button { enabled: true });
        let Some(back) = &self.back else { return };
        push(BACK_TOLD, FieldValue::Text);
        if !back.table.rows.is_empty() {
            let (rows, selected) = (back.table.rows.len(), None);
            push(BACK_TABLE, FieldValue::List { rows, selected });
        }
        if !back.chart.series.is_empty() {
            push(BACK_CHART, FieldValue::Chart);
        }
        if !back.designs.is_empty() {
            push(BACK_COMPUTE, FieldValue::Button { enabled: true });
        }
    }

    /// False when `key` is no row of these.
    pub(super) fn set(
        &mut self,
        study: &mut ParameterStudy,
        key: &str,
        value: &FieldValue,
    ) -> bool {
        let own = self.offered.get(self.chosen);
        let own = own.and_then(|i| study.varied.get(*i)).cloned();
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                let Some(v) = own else { return true };
                let kind = selected
                    .checked_sub(1)
                    .and_then(|k| ScatterKind::ALL.get(k));
                let old = study.scatter_of(&v).cloned();
                let shaped = |k: ScatterKind| k == ScatterKind::WeakestLink;
                let scatter = kind.map(|kind| match (&old, shaped(*kind)) {
                    (Some(old), is) if shaped(old.kind) == is => (*kind, old.wide),
                    (_, true) => (*kind, USUAL_SHAPE),
                    (_, false) => {
                        let all = v.values.all(v.kind);
                        let least = all.iter().map(|v| v.abs()).reduce(f64::max);
                        let wide = USUAL_PART * least.unwrap_or(0.0);
                        (*kind, if wide > 0.0 { wide } else { USUAL_PART })
                    }
                });
                study.set_scatter(&v, scatter);
            }
            (WIDE | SHAPE, FieldValue::Number(wide)) if wide.is_finite() && *wide > 0.0 => {
                if let Some(v) = own {
                    let kind = study.scatter_of(&v).map(|s| s.kind);
                    study.set_scatter(&v, kind.map(|k| (k, *wide)));
                }
            }
            (WIDE | SHAPE, _) => {}
            (PARTS, FieldValue::Integer { value, .. }) => {
                self.parts = (*value).clamp(100, MOST_PARTS) as usize;
            }
            (SPREADS, FieldValue::Number(v)) if v.is_finite() && *v >= 0.0 => {
                self.spreads = *v;
            }
            (FAILING, FieldValue::Number(v)) if (0.0..=100.0).contains(v) => {
                self.failing = *v;
            }
            _ => return false,
        }
        true
    }

    pub(super) fn choose(&mut self, row: Option<usize>) {
        self.chosen = row.unwrap_or(self.chosen);
    }

    /// Says how many parts fail, looks for the design that stays good, or
    /// finds the unknown inputs back.
    pub(super) fn press(
        &mut self,
        key: &str,
        setting: &Setting,
        study: &ParameterStudy,
        shown: &DesignResult,
        row: Option<usize>,
        trusting: &Trusting,
    ) {
        let asked = self.asked(trusting);
        let design = design_of(setting, study, row).unwrap_or_default();
        match key {
            READ => self.told = Some(or_why(share(setting, study, shown, &asked, &design))),
            FIND => {
                let found = robust(setting, study, &asked, &design);
                (self.robust, self.design) = match found {
                    Ok((words, design)) => (words, Some(design)),
                    Err(why) => (why, None),
                };
            }
            BACK => {
                let Some(m) = &study.measured else { return };
                let found = measured::find(setting, study, m, &asked, &design);
                self.back = Some(found.unwrap_or_else(|words| Found {
                    words,
                    ..Found::default()
                }));
            }
            _ => {}
        }
    }

    /// The designs a button is to compute.
    pub(super) fn designs(&self, key: &str) -> Vec<Vec<f64>> {
        match key {
            COMPUTE => self.design.iter().cloned().collect(),
            _ => self
                .back
                .as_ref()
                .map_or_else(Vec::new, |b| b.designs.clone()),
        }
    }

    /// The table `text` as what was measured; what is wrong stays in the
    /// dialog.
    pub(super) fn read_measured(
        &mut self,
        setting: &Setting,
        study: &mut ParameterStudy,
        text: &str,
    ) -> Result<(), &'static str> {
        match measured::read(setting, study, text) {
            Ok(m) => {
                self.why.clear();
                study.measured = Some(m);
                Ok(())
            }
            Err(why) => {
                self.why = why;
                Err("err_ana_vary_sheet")
            }
        }
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        Some(match key {
            TOLD => self.told.as_ref()?.words.clone(),
            FOUND => self.robust.clone(),
            MEASURED_TOLD if self.why.is_empty() => self.measured.clone(),
            MEASURED_TOLD => self.why.clone(),
            BACK_TOLD => self.back.as_ref()?.words.clone(),
            _ => return None,
        })
    }

    pub(super) fn chart(&self, key: &str) -> Chart {
        let own = match key {
            CHART => self.told.as_ref().map(|t| &t.chart),
            _ => self.back.as_ref().map(|b| &b.chart),
        };
        own.cloned().unwrap_or_default()
    }

    fn table(&self) -> Option<&Table> {
        self.back.as_ref().map(|b| &b.table)
    }

    pub(super) fn list(&self, key: &str) -> Vec<ListRow> {
        match key {
            INPUTS => self.rows.iter().cloned().map(text_row).collect(),
            _ => self.table().map_or_else(Vec::new, Table::list),
        }
    }

    pub(super) fn columns(&self, key: &str, lang: Lang) -> Vec<String> {
        match key {
            INPUTS => ["ana_col_parameter", "ana_col_scatter"]
                .map(|h| tr(lang, h).to_owned())
                .to_vec(),
            _ => self.table().map_or_else(Vec::new, |t| t.heads.clone()),
        }
    }
}
