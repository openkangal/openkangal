// SPDX-License-Identifier: AGPL-3.0-or-later
//! The points of a text of numbers: CSV, tab or semicolon separated, or
//! columns with blanks between them, as measuring machines and calculation
//! programs write them (docs/design/table-curve.md, "Reading").
//!
//! What separates the cells is what gives the most lines with numbers. A
//! comma is the decimal sign where it does not separate. Empty lines and
//! lines that begin with `#`, `%`, `!` or `//` say nothing.

use glam::DVec3;

/// The most points a curve may have.
pub const MAX_POINTS: usize = 10_000;
const MAX_COLUMNS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Separator {
    Char(char),
    Blanks,
}

/// What stands between the cells, the likelier first.
const SEPARATORS: [Separator; 4] = [
    Separator::Char('\t'),
    Separator::Char(';'),
    Separator::Char(','),
    Separator::Blanks,
];

#[derive(Clone, Debug, PartialEq)]
pub enum ReadError {
    /// No line with numbers.
    Empty,
    /// No column was chosen.
    NoColumn,
    /// A cell that is no number: its line (from 1) and what it says.
    Cell {
        line: usize,
        text: String,
    },
    /// A line without this column (both from 1).
    Short {
        line: usize,
        column: usize,
    },
    TooMany,
    /// The points are those of a cam that cannot be made: the i18n key of why.
    Cam(&'static str),
}

impl ReadError {
    /// The i18n key, and the place.
    pub fn key(&self) -> (&'static str, String) {
        match self {
            ReadError::Empty => ("err_tc_empty", String::new()),
            ReadError::NoColumn => ("err_tc_no_column", String::new()),
            ReadError::Cell { line, text } => ("err_tc_cell", format!("{line}: {text}")),
            ReadError::Short { line, column } => ("err_tc_short", format!("{line}, {column}")),
            ReadError::TooMany => ("err_tc_many", MAX_POINTS.to_string()),
            ReadError::Cam(why) => (why, String::new()),
        }
    }
}

/// The points of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberTable {
    pub points: Vec<DVec3>,
    /// The line (from 1) of each point in the text.
    pub lines: Vec<usize>,
    /// How many lines with text stand above the first point.
    pub heads: usize,
}

/// What a dialog says about a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableShape {
    /// Lines with numbers.
    pub rows: usize,
    pub columns: usize,
    /// The first columns that hold numbers, three at most (else 0).
    pub suggested: [usize; 3],
}

/// The lines that say something, with their numbers from 1.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let says = |l: &str| !l.is_empty() && !["#", "%", "!", "//"].iter().any(|c| l.starts_with(c));
    (text.lines().enumerate())
        .map(|(k, l)| (k + 1, l.trim()))
        .filter(move |(_, l)| says(l))
}

/// The cells of a line; a quoted one may hold the separator.
fn cells(line: &str, separator: Separator) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in line.chars() {
        let parts = match separator {
            Separator::Char(s) => c == s,
            Separator::Blanks => c.is_whitespace(),
        };
        if c == '"' {
            quoted = !quoted;
        } else if parts && !quoted {
            let empty = out.last().is_some_and(String::is_empty);
            if !(separator == Separator::Blanks && empty) {
                out.push(String::new());
            }
        } else if let Some(cell) = out.last_mut() {
            cell.push(c);
        }
    }
    out.into_iter().map(|c| c.trim().to_owned()).collect()
}

/// A number with a point or a comma as its decimal sign.
fn number(cell: &str) -> Option<f64> {
    // `inf` and `nan` are words here.
    if !cell.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let commas = cell.matches(',').count();
    let value: f64 = match (commas, cell.contains('.')) {
        (0, _) => cell.parse().ok()?,
        (1, false) => cell.replace(',', ".").parse().ok()?,
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn numbers(cells: &[String]) -> usize {
    cells.iter().filter(|c| number(c).is_some()).count()
}

/// What gives the most lines with two numbers and more, else with one.
fn separator(text: &str) -> Separator {
    let score = |s: Separator| {
        let found = lines(text).map(|(_, l)| numbers(&cells(l, s)).min(2));
        found.fold([0usize; 2], |[two, one], n| {
            [two + usize::from(n == 2), one + usize::from(n > 0)]
        })
    };
    let mut best = (SEPARATORS[0], score(SEPARATORS[0]));
    for s in &SEPARATORS[1..] {
        let found = score(*s);
        if found > best.1 {
            best = (*s, found);
        }
    }
    best.0
}

/// The rows, the columns and which of them hold numbers; `None` for a text
/// without numbers.
pub fn shape_of(text: &str) -> Option<TableShape> {
    let separator = separator(text);
    let rows: Vec<Vec<String>> = lines(text).map(|(_, l)| cells(l, separator)).collect();
    let most = rows.iter().map(|r| numbers(r)).max().filter(|n| *n > 0)?;
    // Heads may hold a number or two; the table is where most stand.
    let rows: Vec<_> = rows.iter().filter(|r| numbers(r) >= most.min(2)).collect();
    let columns = rows.iter().map(|r| r.len()).max()?.min(MAX_COLUMNS);
    let holds = |c: &usize| {
        let filled = |r: &&&Vec<String>| r.get(c - 1).is_some_and(|x| number(x).is_some());
        2 * rows.iter().filter(filled).count() > rows.len()
    };
    let mut suggested = [0; 3];
    for (slot, c) in suggested.iter_mut().zip((1..=columns).filter(holds)) {
        *slot = c;
    }
    Some(TableShape {
        rows: rows.len(),
        columns,
        suggested,
    })
}

/// The points of `text` in mm: `columns` (from 1) hold the coordinates (0:
/// zero), `factor` mm to one, `skip` lines left out at the top (`None`: all
/// before the first that has numbers in the chosen columns). A third column
/// the table does not have at all is zero; words above the numbers do not
/// make it one.
pub fn read(
    text: &str,
    mut columns: [usize; 3],
    skip: Option<usize>,
    factor: f64,
) -> Result<NumberTable, ReadError> {
    if columns == [0; 3] {
        return Err(ReadError::NoColumn);
    }
    let separator = separator(text);
    let rows: Vec<(usize, Vec<String>)> = lines(text)
        .filter(|(n, _)| skip.is_none_or(|s| *n > s))
        .map(|(n, l)| (n, cells(l, separator)))
        .collect();
    if columns[2] > 0 && columns[..2] != [0, 0] {
        let has = |r: &(usize, Vec<String>)| r.1.get(columns[2] - 1).is_some_and(|c| !c.is_empty());
        let says = |r: &(usize, Vec<String>), c: usize| {
            c == 0 || r.1.get(c - 1).is_some_and(|x| number(x).is_some())
        };
        // The lines above the first point may be a title of several words.
        let first = rows
            .iter()
            .position(|r| says(r, columns[0]) && says(r, columns[1]));
        let body = &rows[first.filter(|_| skip.is_none()).unwrap_or(0)..];
        if !body.iter().any(has) {
            columns[2] = 0;
        }
    }
    let value = |(line, cells): &(usize, Vec<String>), column: usize| {
        if column == 0 {
            return Ok(0.0);
        }
        let line = *line;
        match cells.get(column - 1).filter(|c| !c.is_empty()) {
            None => Err(ReadError::Short { line, column }),
            Some(cell) => number(cell)
                .map(|v| v * factor)
                .ok_or_else(|| ReadError::Cell {
                    line,
                    text: cell.clone(),
                }),
        }
    };
    let point = |row: &(usize, Vec<String>)| {
        Ok(DVec3::new(
            value(row, columns[0])?,
            value(row, columns[1])?,
            value(row, columns[2])?,
        ))
    };
    let heads = match skip {
        Some(_) => 0,
        None => (rows.iter().position(|r| point(r).is_ok())).unwrap_or(0),
    };
    let rows = &rows[heads..];
    if rows.len() > MAX_POINTS {
        return Err(ReadError::TooMany);
    }
    if rows.is_empty() {
        return Err(ReadError::Empty);
    }
    let points = rows.iter().map(point).collect::<Result<_, ReadError>>()?;
    Ok(NumberTable {
        points,
        lines: rows.iter().map(|r| r.0).collect(),
        heads,
    })
}
