// SPDX-License-Identifier: AGPL-3.0-or-later
//! The answers of a parameter study as pictures (docs/design/
//! parameter-study.md, "Answers"): a result over one input while the others
//! stand where they are put, a line for each of several values of a second
//! one, the designs as a cloud of points, and what goes together.

use super::inputs::{short_name, value_text};
use super::matters::{axis, Matters, Runs};
use super::results::{name_of, offered};
use super::{difference, Setting};
use crate::analysis::{DesignResult, ParameterStudy, VariedValues};
use crate::command::{Chart, Dot, Series};
use crate::i18n::tr;
use crate::table::{head, Cell, Table};
use kangal_optimize::{along_a_line, in_order, Level, Variable};

/// Steps of a drawn curve.
const STEPS: usize = 30;
/// Lines of a second input.
const LINES: usize = 5;
/// The band about a curve is so many times the error of a design foretold.
const BAND: f64 = 2.0;
/// Of pairs that have nothing to do with each other 5 in 100 go together
/// better than this over the root of the designs less one.
const BY_CHANCE: f64 = 1.96;

/// Which input a curve runs along, which has a line for each value, and where
/// the others stand; the inputs by their numbers among those that count.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Way {
    pub(crate) along: usize,
    pub(crate) across: Option<usize>,
    pub(crate) at: Vec<f64>,
}

/// The middle of a range; of materials the first.
pub(super) fn middle(v: &Variable) -> f64 {
    match (v.choices(), v.step) {
        (Some(_), _) => 0.0,
        (None, Some(_)) => (0.5 * (v.low + v.high)).round(),
        (None, None) => 0.5 * (v.low + v.high),
    }
}

impl Runs {
    pub(crate) fn variable(&self, n: usize) -> Option<&Variable> {
        self.variables.get(n)
    }

    /// The place of input `n` among those varied.
    pub(crate) fn varied(&self, n: usize) -> Option<usize> {
        self.inputs.get(n).copied()
    }

    /// Input `n` at `place` in words.
    pub(crate) fn place_text(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        n: usize,
        place: f64,
    ) -> String {
        let own = self.varied(n).and_then(|i| study.varied.get(i));
        own.map_or_else(String::new, |v| {
            value_text(setting.analysis, v, self.value_at(n, place), setting.format)
        })
    }
}

impl Way {
    /// The same for `runs`, whose inputs or ranges may be others now.
    pub(crate) fn fitted(mut self, runs: &Runs) -> Way {
        let all = &runs.variables;
        if self.at.len() != all.len() {
            self.at = all.iter().map(middle).collect();
            self.across = None;
        }
        for (at, v) in self.at.iter_mut().zip(all) {
            *at = match at.is_finite() {
                true => at.clamp(v.low, v.high),
                false => middle(v),
            };
        }
        let is_number = |n: usize| all.get(n).is_some_and(|v| v.choices().is_none());
        if !is_number(self.along) {
            self.along = (0..all.len()).find(|n| is_number(*n)).unwrap_or(0);
        }
        let is_other = |n: &usize| *n != self.along && *n < all.len();
        self.across = self.across.filter(is_other);
        self
    }
}

impl Matters {
    fn believed(&self) -> Option<&kangal_optimize::Trust> {
        let trust = self.trust.as_ref().ok()?;
        (trust.level() != Level::No).then_some(trust)
    }

    /// The result over the input `way` runs along; without a second input
    /// with the band of its error. Nothing of a course that is not believed.
    pub(crate) fn curves(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
        way: &Way,
    ) -> Chart {
        let (f, a, lang) = (setting.format, setting.analysis, setting.lang);
        let q = a.measures(study, result);
        let name = name_of(setting, study, result);
        let runs = &self.runs;
        let own = runs.varied(way.along).and_then(|i| study.varied.get(i));
        let (Some(v), Some(variable)) = (own, runs.variable(way.along)) else {
            return Chart::default();
        };
        let along = a.quantity_of(v);
        let mut series = Vec::new();
        if let Some(trust) = self.believed().filter(|_| variable.choices().is_none()) {
            let line = |name: String, at: &[f64], more: f64| Series {
                name,
                points: (trust.course(at, way.along, STEPS).into_iter())
                    .map(|[x, y]| [f.to_display(along, x), f.to_display(q, y + more)])
                    .collect(),
            };
            match way.across.and_then(|n| Some((n, runs.variable(n)?))) {
                Some((n, second)) => {
                    let places: Vec<f64> = match second.choices() {
                        Some(count) => (0..count).map(|c| c as f64).collect(),
                        None => (0..LINES)
                            .map(|l| l as f64 / (LINES - 1) as f64)
                            .map(|p| second.low + p * (second.high - second.low))
                            .collect(),
                    };
                    for place in places {
                        let mut at = way.at.clone();
                        at[n] = place;
                        let own = runs.place_text(setting, study, n, place);
                        series.push(line(format!("{} = {own}", second.name), &at, 0.0));
                    }
                }
                None => {
                    let band = BAND * trust.error();
                    series.push(line(name.clone(), &way.at, 0.0));
                    for (key, more) in [("ana_answer_above", band), ("ana_answer_below", -band)] {
                        series.push(line(tr(lang, key).to_owned(), &way.at, more));
                    }
                }
            }
        }
        Chart {
            x: axis(head(&short_name(v), f, along)),
            y: axis(head(&name, f, q)),
            series,
        }
    }

    /// The result where the sliders stand, in words.
    pub(crate) fn told_at(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
        way: &Way,
    ) -> String {
        let Some(trust) = self.believed() else {
            return tr(setting.lang, "ana_answer_not_believed").to_owned();
        };
        let (f, q) = (setting.format, setting.analysis.measures(study, result));
        let band = f.result(difference(q), BAND * trust.error());
        tr(setting.lang, "ana_answer_told")
            .replacen("{}", &name_of(setting, study, result), 1)
            .replacen("{}", &f.result(q, trust.value(&way.at)), 1)
            .replacen("{}", &band, 1)
    }
}

/// The designs as points, the result over input `along`, and which row of the
/// table each is; `chosen` is the row that is chosen.
pub(crate) fn cloud(
    setting: &Setting,
    study: &ParameterStudy,
    result: &DesignResult,
    runs: &Runs,
    along: usize,
    chosen: Option<usize>,
) -> (Chart, Vec<Dot>, Vec<usize>) {
    let (f, a) = (setting.format, setting.analysis);
    let own = runs.varied(along).and_then(|i| study.varied.get(i));
    let Some(v) = own else {
        return (Chart::default(), Vec::new(), Vec::new());
    };
    let (x, y) = (a.quantity_of(v), a.measures(study, result));
    let name = name_of(setting, study, result);
    let is_material = matches!(v.values, VariedValues::Materials(_));
    let dot = |((at, value), row): ((&Vec<f64>, &f64), &usize)| {
        let one = |(n, place): (usize, &f64)| {
            let text = runs.place_text(setting, study, n, *place);
            format!("{} = {text}", runs.variables[n].name)
        };
        let words: Vec<String> = at.iter().enumerate().map(one).collect();
        let place = match is_material {
            // Materials stand side by side, from 1.
            true => at[along] + 1.0,
            false => f.to_display(x, at[along]),
        };
        Dot {
            name: words.join(", "),
            at: [place, f.to_display(y, *value)],
            series: 0,
            is_chosen: chosen == Some(*row),
        }
    };
    let all = runs.at.iter().zip(&runs.values).zip(&runs.rows);
    let chart = Chart {
        x: axis(head(&short_name(v), f, x)),
        y: axis(head(&name, f, y)),
        // The colour of the points.
        series: vec![Series {
            name,
            points: Vec::new(),
        }],
    };
    (chart, all.map(dot).collect(), runs.rows.clone())
}

/// How well each input and each other result goes with `result`: along a line,
/// and in order whatever the bend. What chance alone gives is marked.
pub(crate) fn together(
    setting: &Setting,
    study: &ParameterStudy,
    result: &DesignResult,
    runs: &Runs,
) -> Table {
    let lang = setting.lang;
    let heads = [
        "ana_col_goes_with",
        "ana_col_along_line",
        "ana_col_in_order",
    ];
    let least = BY_CHANCE / (runs.values.len().max(2) as f64 - 1.0).sqrt();
    let cells = |name: String, own: &[f64], other: &[f64]| {
        let of = |r: Option<f64>| match r {
            Some(r) if r.abs() < least => Cell::text(format!("({r:.2})")),
            Some(r) => Cell::Number {
                shown: format!("{r:.2}"),
                value: r,
            },
            None => Cell::text("-"),
        };
        vec![
            Cell::text(name),
            of(along_a_line(own, other)),
            of(in_order(own, other)),
        ]
    };
    let mut rows = Vec::new();
    for (n, v) in runs.variables.iter().enumerate() {
        // Materials have no order.
        if v.choices().is_none() {
            let own: Vec<f64> = runs.at.iter().map(|p| p[n]).collect();
            rows.push(cells(v.name.clone(), &own, &runs.values));
        }
    }
    let table = study.outcome.as_ref().map_or(&[][..], |t| &t.rows);
    for o in offered(setting, study) {
        if o.result == *result {
            continue;
        }
        let both = runs.rows.iter().zip(&runs.values).filter_map(|(row, v)| {
            let other = setting
                .analysis
                .result_of(study, table.get(*row)?, &o.result)?;
            other.is_finite().then_some((other, *v))
        });
        let (own, other): (Vec<f64>, Vec<f64>) = both.unzip();
        rows.push(cells(o.name, &own, &other));
    }
    Table {
        heads: heads.map(|h| tr(lang, h).to_owned()).to_vec(),
        rows,
    }
}
