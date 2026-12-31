// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a table of typed texts looks (docs/design/drawing-sheets.md, "Tables"):
//! the widths of its columns, how their texts stand, and whether its cells are
//! worked out from each other.

use crate::cell_formulas::worked_out;
use crate::drafting_symbols::table::{Align, Growth, Table};
use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

/// How the texts of a column stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl ColumnAlign {
    fn align(self) -> Align {
        match self {
            ColumnAlign::Left => Align::Left,
            ColumnAlign::Center => Align::Center,
            ColumnAlign::Right => Align::Right,
        }
    }

    fn word(self) -> &'static str {
        match self {
            ColumnAlign::Left => "left",
            ColumnAlign::Center => "middle",
            ColumnAlign::Right => "right",
        }
    }
}

/// The look of a typed table; the plain one leaves it out of the file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CellsLook {
    /// mm, by column; 0 or absent: as the texts need.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub widths: Vec<f64>,
    /// By column; absent: left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub align: Vec<ColumnAlign>,
    /// Cells that begin with `=` are formulas, not texts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub formulas: bool,
}

impl CellsLook {
    pub fn is_plain(&self) -> bool {
        *self == CellsLook::default()
    }

    /// The table of `rows`.
    pub fn table(&self, rows: &[Vec<String>], header: bool) -> Table {
        let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        let width = |c: usize| self.widths.get(c).copied().filter(|w| *w > 0.0);
        let align = |c: usize| self.align.get(c).copied().unwrap_or_default().align();
        Table {
            widths: (0..cols).map(width).collect(),
            align: (0..cols).map(align).collect(),
            rows: match self.formulas {
                true => worked_out(rows).0,
                false => rows.to_vec(),
            },
            header,
            row_height: 0.0,
            growth: Growth::Down,
        }
    }

    /// Widths and alignments as a person types them: `20 left, 0 right`.
    pub fn columns_text(&self) -> String {
        let one = |c: usize| {
            let width = self.widths.get(c).copied().unwrap_or(0.0);
            let align = self.align.get(c).copied().unwrap_or_default();
            format!("{width} {}", align.word())
        };
        let all: Vec<String> = (0..self.widths.len().max(self.align.len()))
            .map(one)
            .collect();
        all.join(", ")
    }

    /// Reads [`CellsLook::columns_text`]: a width, a word or both for each
    /// column.
    pub fn read_columns(&mut self, text: &str) -> Result<(), &'static str> {
        let (mut widths, mut aligns) = (Vec::new(), Vec::new());
        let columns = text.split(',').map(str::trim);
        for column in columns.take_while(|_| !text.trim().is_empty()) {
            let (mut width, mut align) = (0.0, ColumnAlign::Left);
            for word in column.split_whitespace() {
                let all = [ColumnAlign::Left, ColumnAlign::Center, ColumnAlign::Right];
                if let Some(a) = all.into_iter().find(|a| a.word() == word.to_lowercase()) {
                    align = a;
                    continue;
                }
                width = word.parse().map_err(|_| "err_drw_table_widths")?;
                if !(0.0..=2000.0).contains(&width) {
                    return Err("err_drw_table_widths");
                }
            }
            widths.push(width);
            aligns.push(align);
        }
        // Columns at the end that say nothing are not kept.
        while widths.last() == Some(&0.0) {
            widths.pop();
        }
        while aligns.last() == Some(&ColumnAlign::Left) {
            aligns.pop();
        }
        (self.widths, self.align) = (widths, aligns);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_read_as_they_are_written() {
        let mut look = CellsLook::default();
        look.read_columns("20, 0 right, middle, 15").unwrap();
        assert_eq!(look.widths, [20.0, 0.0, 0.0, 15.0]);
        assert_eq!(look.align[1..], [ColumnAlign::Right, ColumnAlign::Center]);
        assert_eq!(look.columns_text(), "20 left, 0 right, 0 middle, 15 left");
        let mut again = CellsLook::default();
        again.read_columns(&look.columns_text()).unwrap();
        assert_eq!(again, look);
        assert!(again.read_columns("wide").is_err());
        assert!(again.read_columns("-3").is_err());
        again.read_columns("").unwrap();
        assert!(again.is_plain());
    }

    #[test]
    fn only_a_table_that_says_so_is_worked_out() {
        let rows = vec![vec!["2".to_owned(), "=A1*3".to_owned()]];
        let mut look = CellsLook::default();
        assert_eq!(look.table(&rows, false).rows[0][1], "=A1*3");
        look.formulas = true;
        assert_eq!(look.table(&rows, false).rows[0][1], "6");
    }
}
