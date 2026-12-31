// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables and charts of a described kind, as Results and the report show
//! them.

use crate::analysis::{ChartForm, FormCell, FormValues, Line, TableForm};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::{head, Cell, Table};
use crate::units::Quantity;

pub(crate) fn table(words: &Words, form: &TableForm, rows: &[Vec<FormCell>]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let cell = |(cell, column): (&FormCell, &(&str, Quantity))| match cell {
        FormCell::Number(v) => Cell::of(f, column.1, *v),
        FormCell::Text(text) => Cell::text(text),
    };
    let row = |r: &Vec<FormCell>| {
        // Values of an earlier version can lack the last columns.
        let missing = form.columns.iter().skip(r.len()).map(|_| Cell::text(""));
        r.iter()
            .zip(form.columns)
            .map(cell)
            .chain(missing)
            .collect()
    };
    let heads = form.columns.iter().map(|c| head(tr(lang, c.0), f, c.1));
    Table {
        heads: heads.collect(),
        rows: rows.iter().map(row).collect(),
    }
}

pub(crate) fn chart(words: &Words, form: &ChartForm, lines: &[Line]) -> Chart {
    let f = words.format;
    let axis = |(name, q): (&str, Quantity), logarithmic| Axis {
        title: head(tr(words.lang, name), f, q),
        logarithmic,
    };
    let point = |[x, y]: &[f64; 2]| [f.to_display(form.x.1, *x), f.to_display(form.y.1, *y)];
    let line = |(name, points): &Line| Series {
        name: name.clone(),
        points: points.iter().map(point).collect(),
    };
    Chart {
        x: axis(form.x, form.logarithmic[0]),
        y: axis(form.y, form.logarithmic[1]),
        series: lines.iter().map(line).collect(),
    }
}

/// What Results shows of a described kind beside its numbers, by the names
/// of their rows.
#[derive(Default)]
pub(crate) struct OfForm {
    pub(crate) tables: Vec<(&'static TableForm, Table)>,
    pub(crate) charts: Vec<(&'static str, Chart)>,
}

impl OfForm {
    pub(crate) fn read(words: &Words, v: &FormValues) -> OfForm {
        let Some(form) = v.known() else {
            return OfForm::default();
        };
        let own = |t: &'static TableForm| Some((t, table(words, t, v.tables.get(t.id)?)));
        let drawn = |c: &'static ChartForm| Some((c.name, chart(words, c, v.charts.get(c.id)?)));
        OfForm {
            tables: form.tables.iter().filter_map(own).collect(),
            charts: form.charts.iter().filter_map(drawn).collect(),
        }
    }

    pub(crate) fn table(&self, key: &str) -> Option<&Table> {
        let own = self.tables.iter().find(|t| t.0.name == key);
        own.map(|t| &t.1)
    }
}
