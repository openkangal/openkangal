// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design tables as data (docs/design/design-table.md): a table of
//! configurations (columns of values, one row per size), how it is read
//! from and written to comma, semicolon or tab separated text, and how a
//! cell becomes a value. The document operations are in `knowledge.rs`.

use super::condition::{self, Cond};
use super::expr::{self, BareUnits, FormulaError, UnitLit};
use super::value::{read_words, truth_of, Held, Val};
use super::{ParamId, ParamKind, ParamRef};
use kangal_base::csv;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The row of Design Table's dialog that takes the text of a table file.
pub const FILE_ROW: &str = "f_dt_file";

/// The most rows and columns a table may have.
pub const MAX_ROWS: usize = 10_000;
pub const MAX_COLUMNS: usize = 200;

/// One column driving one parameter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableLink {
    /// The column's index in [`DesignTable::columns`].
    pub column: usize,
    pub target: ParamRef,
}

/// A design table (`DesignTable.N`), stored in the part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignTable {
    pub id: ParamId,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// The headers as written, the unit included (`Bore (mm)`).
    pub columns: Vec<String>,
    /// The cells as written; every row is as long as `columns`.
    pub rows: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<TableLink>,
    /// The Integer user parameter holding the active configuration
    /// (1 is the first row).
    pub row: ParamId,
    /// The lasting number of each row (table_rows.rs); none while the rows
    /// are 1, 2, 3 in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_ids: Vec<super::table_rows::RowId>,
    /// The highest number a row ever had, kept with `row_ids`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rows_made: super::table_rows::RowId,
    /// Where the table was read from, to read it again and write it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Why a text is not a table.
#[derive(Clone, Debug, PartialEq)]
pub enum TableError {
    /// No header or no row.
    Empty,
    /// An unclosed quoted cell.
    Quote,
    /// A data row (from 1) longer than the header.
    TooManyCells(usize),
    /// Two columns of one name.
    Duplicate(String),
    /// A column (from 1) without a name.
    NoName(usize),
    TooLarge,
}

impl TableError {
    /// The i18n key and what fills its `{}`.
    pub fn key(&self) -> (&'static str, String) {
        match self {
            TableError::Empty => ("err_dt_empty", String::new()),
            TableError::Quote => ("err_dt_quote", String::new()),
            TableError::TooManyCells(r) => ("err_dt_cells", r.to_string()),
            TableError::Duplicate(n) => ("err_dt_duplicate", n.clone()),
            TableError::NoName(c) => ("err_dt_no_name", c.to_string()),
            TableError::TooLarge => ("err_dt_large", String::new()),
        }
    }
}

/// The rows of `text`, each a list of cells.
fn records(text: &str) -> Result<Vec<Vec<String>>, TableError> {
    let found = csv::rows(text, csv::separator(text));
    if found.open_quote.is_some() {
        return Err(TableError::Quote);
    }
    if found.rows.is_empty() {
        return Err(TableError::Empty);
    }
    Ok(found.rows.into_iter().map(|r| r.cells).collect())
}

/// The rows of any table written as text, every one as it is; short rows are
/// filled with empty cells.
pub fn read_cells(text: &str) -> Result<Vec<Vec<String>>, TableError> {
    let mut rows = records(text)?;
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns > MAX_COLUMNS || rows.len() > MAX_ROWS {
        return Err(TableError::TooLarge);
    }
    for r in &mut rows {
        r.resize(columns, String::new());
    }
    Ok(rows)
}

/// The header and rows of a table written as text; row 1 holds the column
/// names, every later row one configuration. Short rows are filled with
/// empty cells.
#[allow(clippy::type_complexity)]
pub fn read_text(text: &str) -> Result<(Vec<String>, Vec<Vec<String>>), TableError> {
    let mut records = records(text)?;
    if records.len() < 2 {
        return Err(TableError::Empty);
    }
    let columns = records.remove(0);
    if columns.len() > MAX_COLUMNS || records.len() > MAX_ROWS {
        return Err(TableError::TooLarge);
    }
    for (i, c) in columns.iter().enumerate() {
        let name = header_name(c);
        if name.is_empty() {
            return Err(TableError::NoName(i + 1));
        }
        if columns[..i].iter().any(|o| header_name(o) == name) {
            return Err(TableError::Duplicate(name.to_owned()));
        }
    }
    for (i, row) in records.iter_mut().enumerate() {
        if row.len() > columns.len() {
            return Err(TableError::TooManyCells(i + 1));
        }
        row.resize(columns.len(), String::new());
    }
    Ok((columns, records))
}

/// The table as text with `sep` between the cells.
pub fn write_text(columns: &[String], rows: &[Vec<String>], sep: char) -> String {
    let rows = rows.iter().map(Vec::as_slice);
    std::iter::once(columns)
        .chain(rows)
        .map(|row| csv::line(row, sep))
        .collect()
}

/// The separator a file of this name is written with.
pub fn separator_of_file(name: &str) -> char {
    if name.to_ascii_lowercase().ends_with(".csv") {
        ','
    } else {
        '\t'
    }
}

/// The column's name without its unit: `Bore` of `Bore (mm)`.
pub fn header_name(header: &str) -> &str {
    match header_parts(header) {
        (name, Some(_)) => name,
        _ => header.trim(),
    }
}

/// The unit written in the header, `mm` of `Bore (mm)`.
pub fn header_unit(header: &str) -> Option<UnitLit> {
    header_parts(header).1
}

fn header_parts(header: &str) -> (&str, Option<UnitLit>) {
    let h = header.trim();
    let Some(inner) = h.strip_suffix(')') else {
        return (h, None);
    };
    let Some(open) = inner.rfind('(') else {
        return (h, None);
    };
    let unit = inner[open + 1..].trim();
    // Any unit of the formula language that a parameter can hold.
    let fits = |u: &UnitLit| u.dim() == expr::Dim::LENGTH || u.dim() == expr::Dim::ANGLE;
    match UnitLit::from_name(unit).filter(fits) {
        Some(u) => (inner[..open].trim_end(), Some(u)),
        None => (h, None),
    }
}

/// The value (mm, radians or the number) a cell gives a parameter of
/// `kind`. A number without unit is in the header's unit, else mm and
/// degrees, as in a formula.
pub fn cell_value(header: &str, cell: &str, kind: ParamKind) -> Result<f64, FormulaError> {
    let e = expr::parse(cell, &|_| None)?;
    if !e.refs().is_empty() {
        return Err(FormulaError::UnknownName(cell.trim().to_owned()));
    }
    let bare = match header_unit(header) {
        Some(u) => BareUnits {
            length: u.factor(),
            angle: u.factor(),
            other: None,
        },
        None => BareUnits::FORMULA,
    };
    let q = expr::eval(&e, &|_| Err(FormulaError::Empty), bare)?;
    // A number in a column whose unit does not fit the parameter.
    if let Some(u) = header_unit(header) {
        if q.bare && u.dim() != expr::Dim::of(kind) {
            return Err(FormulaError::Result {
                expected: expr::Dim::of(kind),
                found: u.dim(),
            });
        }
    }
    expr::assign(q, kind, bare)
}

/// What a cell gives a parameter of any kind; `options`: the choices of one
/// that is a choice. Yes and no are written `yes`, `no`, `true`, `false`, `1`
/// or `0`; an empty cell is neither.
pub fn cell_held(
    header: &str,
    cell: &str,
    kind: ParamKind,
    options: &[String],
) -> Result<Held, FormulaError> {
    match kind.is_number() {
        true => cell_value(header, cell, kind).map(Held::Number),
        false => read_words(cell, kind, options),
    }
}

impl DesignTable {
    /// The column a parameter is linked to.
    pub fn column_of(&self, target: &ParamRef) -> Option<usize> {
        self.links
            .iter()
            .find(|l| &l.target == target)
            .map(|l| l.column)
    }

    /// The column of this name (with or without its unit), any case.
    pub fn column_named(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| {
            header_name(c).eq_ignore_ascii_case(name.trim()) || c.eq_ignore_ascii_case(name.trim())
        })
    }

    /// `Row 2, column Bore`: how a refusal names a cell (row from 0).
    pub fn cell_name(&self, row: usize, column: usize) -> (usize, String) {
        let name = self.columns.get(column).map_or("", |c| header_name(c));
        (row + 1, name.to_owned())
    }

    /// The rows (from 0) that pass `filter`: a condition over column
    /// names (`Bore > 40 and Wall < 8`), else a text some cell contains.
    pub fn matching_rows(&self, filter: &str) -> Vec<usize> {
        let filter = filter.trim();
        let all = 0..self.rows.len();
        if filter.is_empty() {
            return all.collect();
        }
        let column = |name: &str| {
            self.column_named(name)
                .map(|c| ParamRef::User(ParamId(c as u64)))
        };
        match condition::parse(filter, &column) {
            // A name alone is searched as a text, unless its column says yes
            // and no.
            Ok(Cond::Is(expr::Expr::Ref(r))) if !self.is_truth(&r) => self.rows_with(filter),
            Ok(cond) => all
                .filter(|&i| {
                    let value = |r: &ParamRef| {
                        let ParamRef::User(ParamId(c)) = r else {
                            return Err(FormulaError::Empty);
                        };
                        let c = *c as usize;
                        let header = &self.columns[c];
                        let cell = self.rows[i][c].trim();
                        let kind = match header_unit(header).map(|u| u.dim()) {
                            Some(d) if d == expr::Dim::ANGLE => ParamKind::Angle,
                            Some(_) => ParamKind::Length,
                            None => ParamKind::Real,
                        };
                        if let Ok(v) = cell_value(header, cell, kind) {
                            return Ok(Val::new(Held::Number(v), kind, &[]));
                        }
                        Ok(match truth_of(cell) {
                            Some(yes) => Val::Truth(yes),
                            None => Val::Text(cell.to_owned()),
                        })
                    };
                    cond.eval_any(&value) == Ok(true)
                })
                .collect(),
            Err(_) => self.rows_with(filter),
        }
    }

    /// The rows with a cell that contains `text`, any case.
    fn rows_with(&self, text: &str) -> Vec<usize> {
        let text = text.to_lowercase();
        let has = |i: &usize| {
            let mut cells = self.rows[*i].iter();
            cells.any(|c| c.to_lowercase().contains(&text))
        };
        (0..self.rows.len()).filter(has).collect()
    }

    /// Does every cell of the column `r` stands for say yes or no?
    fn is_truth(&self, r: &ParamRef) -> bool {
        let ParamRef::User(ParamId(c)) = r else {
            return false;
        };
        let mut cells = self.rows.iter().filter_map(|r| r.get(*c as usize));
        cells.all(|c| truth_of(c).is_some())
    }

    /// The kind a new parameter for `column` would have: from the header's
    /// unit, else from the units in the cells, else Integer when every
    /// value is whole, else Real; Truth when all say yes or no. `None` when
    /// the cells are no values.
    pub fn kind_of_column(&self, column: usize) -> Option<ParamKind> {
        let header = self.columns.get(column)?;
        if let Some(u) = header_unit(header) {
            return Some(match u.dim() == expr::Dim::ANGLE {
                true => ParamKind::Angle,
                false => ParamKind::Length,
            });
        }
        let cells = || self.rows.iter().filter_map(|r| r.get(column));
        for kind in [ParamKind::Integer, ParamKind::Real, ParamKind::Length] {
            if cells().all(|c| cell_value(header, c, kind).is_ok()) {
                // A bare number fits any kind; a unit rules the first two
                // out.
                return Some(kind);
            }
        }
        if cells().all(|c| cell_value(header, c, ParamKind::Angle).is_ok()) {
            return Some(ParamKind::Angle);
        }
        cells()
            .all(|c| truth_of(c).is_some())
            .then_some(ParamKind::Truth)
    }
}
