// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table typed for a described load (`kangal_model::analysis::RowsForm`)
//! as rows of its dialog, with a picture, and as a line of the report.

use crate::analysis::{Item, Load, RowsForm};
use crate::command::{Axis, Chart, Field, FieldValue, Series};
use crate::i18n::{tr, Lang};

const CHART: &str = "f_ana_rows_chart";
const BAD: &str = "err_ana_rows";
const LACKING: &str = "err_ana_rows_missing";

/// The rows as the document keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct TypedRows(Vec<Vec<f64>>);

/// `0 1; 5 2`, or the columns of a spreadsheet. The end of a line counts
/// only as a space: a row has as many numbers as there are columns.
pub(super) fn typed(text: &str, columns: usize) -> Result<Vec<Vec<f64>>, &'static str> {
    let apart = |c: char| c.is_whitespace() || c == ';';
    let numbers = text.split(apart).filter(|t| !t.is_empty()).map(|t| {
        // `20, 0.01` is clear; a comma within a number is not.
        let v = t.strip_suffix(',').unwrap_or(t).parse::<f64>();
        v.ok().filter(|v| v.is_finite()).ok_or(BAD)
    });
    let numbers = numbers.collect::<Result<Vec<f64>, _>>()?;
    if numbers.len() % columns != 0 {
        return Err(BAD);
    }
    Ok(numbers.chunks_exact(columns).map(<[f64]>::to_vec).collect())
}

pub(super) fn written(rows: &[Vec<f64>]) -> String {
    let row = |r: &Vec<f64>| {
        let all: Vec<String> = r.iter().map(f64::to_string).collect();
        all.join(" ")
    };
    let all: Vec<String> = rows.iter().map(row).collect();
    all.join("; ")
}

impl TypedRows {
    pub(super) fn of(item: &Item<Load>) -> TypedRows {
        TypedRows(item.rows.clone())
    }

    /// The rows as they go into the load `l`: none when it asks for no
    /// table, or for one of other columns than were typed.
    pub(super) fn into_load(self, l: Load) -> Vec<Vec<f64>> {
        match l.rows_form() {
            Some(f) if f.takes(&self.0) => self.0,
            _ => Vec::new(),
        }
    }

    /// Why `l` cannot have them.
    pub(super) fn problem(&self, l: Load) -> Option<&'static str> {
        let form = l.rows_form()?;
        match form.takes(&self.0) {
            true => None,
            false if self.0.is_empty() => Some(LACKING),
            false => Some(BAD),
        }
    }

    fn fitting(&self, form: &RowsForm) -> &[Vec<f64>] {
        let fits = self.0.iter().all(|r| r.len() == form.columns);
        if fits {
            &self.0
        } else {
            &[]
        }
    }

    pub(super) fn push_rows(&self, l: Load, out: &mut Vec<Field>) {
        let Some(form) = l.rows_form() else { return };
        let row = |key, value| Field { key, value };
        out.push(row(form.key, FieldValue::Edit));
        if form.takes(&self.0) && self.0.len() > 1 {
            out.push(row(CHART, FieldValue::Chart));
        }
    }

    pub(super) fn text(&self, l: Load, key: &str) -> Option<String> {
        let form = l.rows_form().filter(|f| f.key == key)?;
        Some(written(self.fitting(form)))
    }

    /// The user typed `text` into row `key`, which may be another's.
    pub(super) fn set_text(&mut self, l: Load, key: &str, text: &str) -> Result<(), &'static str> {
        let Some(form) = l.rows_form().filter(|f| f.key == key) else {
            return Ok(());
        };
        let rows = typed(text, form.columns)?;
        if !rows.is_empty() && !form.takes(&rows) {
            return Err(BAD);
        }
        self.0 = rows;
        Ok(())
    }

    /// The picture for row `key`, when it is the one of this table.
    pub(super) fn chart(&self, l: Load, key: &str, lang: Lang) -> Option<Chart> {
        let form = l.rows_form().filter(|_| key == CHART)?;
        let axis = |key| Axis {
            title: tr(lang, key).to_owned(),
            logarithmic: false,
        };
        let lines = (form.lines)(self.fitting(form)).into_iter();
        Some(Chart {
            x: axis(form.axes[0]),
            y: axis(form.axes[1]),
            series: lines
                .map(|(name, points)| Series { name, points })
                .collect(),
        })
    }
}

/// The table of `item` in the report; empty without one.
pub(crate) fn said(item: &Item<Load>, lang: Lang) -> String {
    match item.what.rows_form() {
        Some(form) if !item.rows.is_empty() => {
            format!("; {}: {}", tr(lang, form.key), written(&item.rows))
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_typed_or_pasted() {
        let two = vec![vec![0.0, 30.0, 0.5], vec![1.0, 28.0, 0.6]];
        assert_eq!(typed("0 30 0.5; 1 28 0.6", 3), Ok(two.clone()));
        assert_eq!(typed("0\t30\t0.5\r\n1\t28\t0.6\r\n", 3), Ok(two.clone()));
        assert_eq!(typed(&written(&two), 3), Ok(two));
        assert_eq!(typed("", 3), Ok(Vec::new()));
        assert!(typed("0 30", 3).is_err() && typed("0 x 1", 3).is_err());
    }
}
