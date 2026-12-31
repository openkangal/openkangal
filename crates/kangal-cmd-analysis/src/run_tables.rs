// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the numbers of a study went over its computations, as a table, a curve
//! and in words (docs/design/analysis-results-kept.md, "Over the
//! computations").

use crate::analysis::{Study, StudyRun};
use crate::command::{Axis, Chart, Series};
use crate::i18n::{tr, Lang};
use crate::picture::Words;
use crate::result_tables::number_cell;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};

/// Worked out beside the solution, when its kind does not give it itself.
const BESIDE: [(&str, &str, Q); 2] = [
    ("mass", "ana_mass", Q::Mass),
    ("safety", "ana_safety", Q::Real),
];

/// A value that is followed: a number, or one place of a list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Followed {
    id: &'static str,
    place: usize,
    pub name: String,
    quantity: Q,
}

impl Followed {
    fn of(&self, run: &StudyRun) -> Option<f64> {
        run.number_at(self.id, self.place)
    }
}

/// The values the computations of `study` gave, in the order of its kind.
pub(crate) fn followed(study: &Study, words: &Words) -> Vec<Followed> {
    let given = study.kind.about().gives.numbers.iter();
    let given = given.map(|g| (g.id, g.name, g.quantity));
    let mut out: Vec<Followed> = Vec::new();
    for (id, name, quantity) in given.chain(BESIDE) {
        if out.iter().any(|f| f.id == id) {
            continue;
        }
        let long = |r: &StudyRun| r.numbers.get(id).map_or(0, Vec::len);
        let longest = study.runs.iter().map(long).max().unwrap_or(0);
        let name = tr(words.lang, name);
        out.extend((0..longest).map(|place| Followed {
            id,
            place,
            name: match longest {
                1 => name.to_owned(),
                _ => format!("{name} {}", place + 1),
            },
            quantity,
        }));
    }
    out
}

/// A number the last computation of a study gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    /// What it is in files, the same in every language, and its place in a
    /// list, counted from 1; 0: it is a single one.
    pub id: &'static str,
    pub place: usize,
    pub name: String,
    pub quantity: Q,
    /// In the unit it is held in.
    pub value: f64,
}

/// The numbers of the last computation of `study`, in the order of its kind.
pub fn last_numbers(study: &Study, lang: Lang, format: &NumberFormat) -> Vec<Told> {
    let Some(last) = study.runs.last() else {
        return Vec::new();
    };
    let told = |f: Followed| {
        Some(Told {
            value: f.of(last)?,
            place: match last.numbers.get(f.id) {
                Some(all) if all.len() > 1 => f.place + 1,
                _ => 0,
            },
            id: f.id,
            name: f.name,
            quantity: f.quantity,
        })
    };
    let words = Words { lang, format };
    followed(study, &words)
        .into_iter()
        .filter_map(told)
        .collect()
}

/// A row for each computation.
pub(crate) fn table(study: &Study, words: &Words) -> Table {
    let (lang, f) = (words.lang, words.format);
    let values = followed(study, words);
    let mut heads = vec![
        tr(lang, "ana_col_run").to_owned(),
        tr(lang, "ana_rep_elements").to_owned(),
    ];
    heads.extend(values.iter().map(|v| head(&v.name, f, v.quantity)));
    let row = |r: &StudyRun| {
        let mut row = vec![
            Cell::text(r.number.to_string()),
            Cell::text(r.elements.to_string()),
        ];
        row.extend(values.iter().map(|v| number_cell(f, v.quantity, v.of(r))));
        row
    };
    Table {
        heads,
        rows: study.runs.iter().map(row).collect(),
    }
}

/// `value` over the computations; none while there is only one.
pub(crate) fn chart(study: &Study, value: &Followed, words: &Words) -> Option<Chart> {
    let point = |r: &StudyRun| {
        let v = value.of(r).unwrap_or(f64::NAN);
        [
            f64::from(r.number),
            words.format.to_display(value.quantity, v),
        ]
    };
    let points: Vec<_> = study.runs.iter().map(point).collect();
    let known = points.iter().filter(|p| p[1].is_finite()).count();
    (known > 1).then(|| Chart {
        x: Axis {
            title: tr(words.lang, "ana_col_run").to_owned(),
            logarithmic: false,
        },
        y: Axis {
            title: head(&value.name, words.format, value.quantity),
            logarithmic: false,
        },
        series: vec![Series {
            name: value.name.clone(),
            points,
        }],
    })
}

/// How `value` of the last computation stands against that at `row`; `None`
/// when one of them has none.
pub(crate) fn change(study: &Study, value: &Followed, row: usize, words: &Words) -> Option<String> {
    let (last, then) = (study.runs.last()?, study.runs.get(row)?);
    let [now, before] = [value.of(last)?, value.of(then)?];
    let shown = |v| words.format.result(value.quantity, v);
    // Of nothing there is no part.
    let part = (before != 0.0).then(|| 100.0 * (now - before) / before.abs());
    let part = part.map_or(String::new(), |p| format!(" ({p:+.1} %)"));
    let text = tr(words.lang, "ana_run_change");
    let parts = [&then.number.to_string(), &shown(before), &shown(now)];
    let text = parts
        .iter()
        .fold(text.to_owned(), |t, p| t.replacen("{}", p, 1));
    Some(text + &part)
}

#[cfg(test)]
#[path = "run_tables_tests.rs"]
mod tests;
