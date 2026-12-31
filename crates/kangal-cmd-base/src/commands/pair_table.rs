// SPDX-License-Identifier: AGPL-3.0-or-later
//! A table of two columns of numbers with units in a dialog, the first one
//! rising: a value over time, a lift over an angle. Typed cell by cell or
//! pasted as a whole.

use crate::command::{number_text, Cell, FieldValue, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

/// What the two columns hold, and their heads (i18n keys).
#[derive(Clone, Copy, Debug)]
pub struct Pairs {
    pub quantities: [Quantity; 2],
    pub heads: [&'static str; 2],
}

impl Pairs {
    /// `v` as a cell shows it: enough digits to say what was typed.
    fn shown(&self, column: usize, v: f64, f: &NumberFormat) -> String {
        number_text(v / f.column(self.quantities[column]).1, 6)
    }

    fn number(&self, column: usize, text: &str, f: &NumberFormat) -> Option<f64> {
        let text = text.trim().replace(',', ".").replace('\u{2212}', "-");
        let v = f.parse_quantity(self.quantities[column], &text).ok()?;
        v.is_finite().then_some(v)
    }

    pub fn sheet(&self, points: &[[f64; 2]], f: &NumberFormat, lang: Lang) -> Sheet {
        let head = |k: usize| {
            let name = tr(lang, self.heads[k]);
            match f.column(self.quantities[k]).0 {
                "" => name.to_owned(),
                unit => format!("{name} ({unit})"),
            }
        };
        let row = |p: &[f64; 2]| {
            let cell = |k: usize| Cell::typed(self.shown(k, p[k], f), true);
            SheetRow::of(vec![cell(0), cell(1)])
        };
        Sheet {
            columns: vec![head(0), head(1)],
            rows: points.iter().map(row).collect(),
        }
    }

    /// `text` typed into a cell. The rows stay in the order of the first
    /// column; the new place of the row.
    pub fn type_in(
        &self,
        points: &mut Vec<[f64; 2]>,
        (row, column): (usize, usize),
        text: &str,
        f: &NumberFormat,
    ) -> Result<Option<usize>, &'static str> {
        let Some(own) = points.get(row).copied().filter(|_| column < 2) else {
            return Ok(None);
        };
        // A number left as it is shown keeps the digits it has.
        if text.trim() == self.shown(column, own[column], f) {
            return Ok(Some(row));
        }
        let mut new = own;
        new[column] = self.number(column, text, f).ok_or("err_pairs_number")?;
        points.remove(row);
        let at = points.partition_point(|p| p[0] < new[0]);
        points.insert(at, new);
        Ok(Some(at))
    }

    /// A pasted table: two numbers in a line, parted by a tab, a semicolon or
    /// spaces. A first line without numbers is its heading.
    pub fn read(&self, text: &str, f: &NumberFormat) -> Result<Vec<[f64; 2]>, &'static str> {
        let mut out = Vec::new();
        for (i, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let cells: Vec<&str> = match ['\t', ';'].iter().find(|c| line.contains(**c)) {
                Some(by) => line.split(*by).map(str::trim).collect(),
                None => line.split_whitespace().collect(),
            };
            let number = |k: usize| self.number(k, cells.get(k)?, f);
            match (number(0), number(1)) {
                (Some(a), Some(b)) => out.push([a, b]),
                _ if i == 0 => {}
                _ => return Err("err_pairs_paste"),
            }
        }
        out.sort_by(|a: &[f64; 2], b| a[0].total_cmp(&b[0]));
        Ok(out)
    }

    /// The table as text, as [`Pairs::read`] takes it.
    pub fn lines(&self, points: &[[f64; 2]], f: &NumberFormat) -> String {
        let line = |p: &[f64; 2]| format!("{}\t{}", self.shown(0, p[0], f), self.shown(1, p[1], f));
        points.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

/// The row of a dialog that shows `points`.
pub fn field(points: &[[f64; 2]], selected: Option<usize>) -> FieldValue {
    FieldValue::Table {
        rows: points.len(),
        selected,
    }
}

/// A new row after the last, as far on as the last is from the one before; its
/// place.
pub fn add(points: &mut Vec<[f64; 2]>) -> usize {
    let new = match points[..] {
        [] => [0.0, 0.0],
        [one] => [one[0] + 1.0, one[1]],
        [.., a, b] => [b[0] + (b[0] - a[0]).abs().max(1e-6), b[1]],
    };
    points.push(new);
    points.len() - 1
}

/// Takes the row `at` away, else the last one.
pub fn remove(points: &mut Vec<[f64; 2]>, at: Option<usize>) {
    if let Some(last) = points.len().checked_sub(1) {
        points.remove(at.unwrap_or(last).min(last));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIRS: Pairs = Pairs {
        quantities: [Quantity::Angle, Quantity::Length],
        heads: ["", ""],
    };

    #[test]
    fn a_table_is_pasted_and_typed_into() {
        let f = NumberFormat::default();
        let text = "angle\tlift\n120\t20\n0\t0\n";
        let mut points = PAIRS.read(text, &f).unwrap();
        assert_eq!(points, [[0.0, 0.0], [120f64.to_radians(), 20.0]]);
        assert_eq!(PAIRS.read("0;0\n120;20", &f), Ok(points.clone()));
        assert_eq!(PAIRS.read("0 0\nx y", &f), Err("err_pairs_paste"));
        assert_eq!(PAIRS.read(&PAIRS.lines(&points, &f), &f).unwrap().len(), 2);
        // A row whose angle grows past the others goes to its place.
        assert_eq!(PAIRS.type_in(&mut points, (0, 0), "180", &f), Ok(Some(1)));
        assert!((points[1][0].to_degrees() - 180.0).abs() < 1e-9);
        let no = PAIRS.type_in(&mut points, (0, 1), "far", &f);
        assert_eq!(no, Err("err_pairs_number"));
        assert_eq!(add(&mut points), 2);
        assert!((points[2][0].to_degrees() - 240.0).abs() < 1e-9);
        remove(&mut points, None);
        assert_eq!(points.len(), 2);
    }
}
