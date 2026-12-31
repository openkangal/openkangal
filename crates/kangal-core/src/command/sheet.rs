// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables, charts and lists with levels in a dialog, and its columns: what a
//! command says of the rows [`FieldValue::Table`](super::FieldValue::Table),
//! [`FieldValue::Chart`](super::FieldValue::Chart) and
//! [`FieldValue::List`](super::FieldValue::List).

/// One cell of a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    /// The user can type into it.
    pub edit: bool,
    /// The texts it takes, where there are few: front ends offer them.
    pub options: Vec<String>,
}

impl Cell {
    /// Text to read.
    pub fn text(text: impl Into<String>) -> Cell {
        Cell {
            text: text.into(),
            ..Cell::default()
        }
    }

    /// Text to type over, while `edit`.
    pub fn typed(text: impl Into<String>, edit: bool) -> Cell {
        Cell {
            edit,
            ..Cell::text(text)
        }
    }

    /// One of `options`, while `edit`.
    pub fn chosen<T: Into<String>>(
        text: impl Into<String>,
        options: impl IntoIterator<Item = T>,
        edit: bool,
    ) -> Cell {
        Cell {
            options: options.into_iter().map(Into::into).collect(),
            ..Cell::typed(text, edit)
        }
    }
}

/// One row of a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetRow {
    pub cells: Vec<Cell>,
    /// It starts a group: its first cell is the name of the rows below.
    pub heading: bool,
    /// A heading whose group folds, and whether it is open; a click on it is
    /// a row chosen.
    pub open: Option<bool>,
    /// In a folded group: front ends leave the row out, but it can still be
    /// read and typed into by its name.
    pub hidden: bool,
}

impl SheetRow {
    pub fn heading(text: impl Into<String>) -> SheetRow {
        SheetRow {
            cells: vec![Cell::text(text)],
            heading: true,
            ..SheetRow::default()
        }
    }

    /// A heading whose rows fold away.
    pub fn folding(text: impl Into<String>, open: bool) -> SheetRow {
        SheetRow {
            open: Some(open),
            ..SheetRow::heading(text)
        }
    }

    pub fn of(cells: Vec<Cell>) -> SheetRow {
        SheetRow {
            cells,
            ..SheetRow::default()
        }
    }
}

/// The contents of a [`FieldValue::Table`](super::FieldValue::Table).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub columns: Vec<String>,
    pub rows: Vec<SheetRow>,
}

impl Sheet {
    /// The row and the column of a cell named `Density, Value`: a row by its
    /// first cell, a column by its name; `#0, #1`: both counted from zero.
    pub fn place(&self, cell: &str) -> Option<(usize, usize)> {
        let (row, column) = cell.rsplit_once(',')?;
        let rows = self.rows.iter().map(|r| match r.heading {
            true => None,
            false => r.cells.first().map(|c| c.text.as_str()),
        });
        let columns = self.columns.iter().map(|c| Some(c.as_str()));
        Some((position(row, rows)?, position(column, columns)?))
    }

    /// Can the user type into this cell?
    pub fn takes(&self, (row, column): (usize, usize)) -> bool {
        let cell = self.rows.get(row).and_then(|r| r.cells.get(column));
        cell.is_some_and(|c| c.edit)
    }
}

/// The place of `name` among `all`, or the number after a `#` when there are
/// as many.
fn position<'a>(name: &str, mut all: impl Iterator<Item = Option<&'a str>>) -> Option<usize> {
    let name = name.trim();
    match name.strip_prefix('#') {
        Some(number) => {
            let at: usize = number.parse().ok()?;
            all.nth(at).map(|_| at)
        }
        None => all.position(|n| n.is_some_and(|n| n.eq_ignore_ascii_case(name))),
    }
}

/// Splits the name of a cell, `row[a, b]`, into the key of its table and the
/// place in it.
pub fn cell_name(key: &str) -> Option<(&str, &str)> {
    let (key, cell) = key.split_once('[')?;
    Some((key, cell.strip_suffix(']')?))
}

/// An axis of a chart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Axis {
    pub title: String,
    pub logarithmic: bool,
}

/// One line of a chart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub name: String,
    /// One that is no number is a gap: the line ends before it and goes on
    /// after it.
    pub points: Vec<[f64; 2]>,
}

/// The contents of a [`FieldValue::Chart`](super::FieldValue::Chart).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub x: Axis,
    pub y: Axis,
    pub series: Vec<Series>,
}

/// A named point of a chart that can be clicked (`Command::chart_dots`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dot {
    pub name: String,
    pub at: [f64; 2],
    /// The series of the chart whose colour it has.
    pub series: usize,
    pub is_chosen: bool,
}

/// How a row of a list stands in a tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub depth: usize,
    /// A branch, open or not; a click on it opens or closes it.
    pub open: Option<bool>,
}

/// A wide dialog in three columns: each of the two keys is the row the column
/// starts with; the rows before stand at the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogColumns {
    pub middle: &'static str,
    pub right: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_found_by_name_and_by_number() {
        let row = |name: &str| SheetRow::of(vec![Cell::text(name), Cell::typed("1", true)]);
        let sheet = Sheet {
            columns: vec!["Property".into(), "Value".into()],
            rows: vec![
                SheetRow::heading("Density"),
                row("Density"),
                row("Young's modulus, x"),
            ],
        };
        assert_eq!(sheet.place("density, value"), Some((1, 1)));
        assert_eq!(sheet.place("Young's modulus, x, Value"), Some((2, 1)));
        assert_eq!(sheet.place("#2, #1"), Some((2, 1)));
        assert_eq!(sheet.place("Yield, Value"), None);
        assert_eq!(sheet.place("#3,#1"), None);
        assert!(sheet.takes((1, 1)) && !sheet.takes((1, 0)) && !sheet.takes((0, 1)));
        assert_eq!(cell_name("f_x[#2,#1]"), Some(("f_x", "#2,#1")));
        assert_eq!(cell_name("f_x"), None);
    }
}
