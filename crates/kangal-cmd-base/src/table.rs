// SPDX-License-Identifier: AGPL-3.0-or-later
//! A table of results (docs/design/analysis-results-kept.md, "Tables"):
//! shown in a dialog, saved as a file for a spreadsheet, written into the
//! report. Its texts are in the units and decimals of the user.

use crate::command::{FileRequest, ListRow};
use crate::units::{NumberFormat, Quantity as Q};

/// A cell: a text, or a number as it is shown and as it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    Number {
        shown: String,
        /// In the unit shown.
        value: f64,
    },
}

impl Cell {
    pub fn text(text: impl Into<String>) -> Cell {
        Cell::Text(text.into())
    }

    /// `v` of quantity `q`, without its unit: the head of the column has it.
    pub fn of(f: &NumberFormat, q: Q, v: f64) -> Cell {
        Cell::Number {
            shown: f.result_number(q, v),
            value: f.to_display(q, v),
        }
    }

    /// A part of a whole, 0 to 1, as percent.
    pub fn percent(part: f64) -> Cell {
        Cell::Number {
            shown: format!("{:.1}", 100.0 * part),
            value: 100.0 * part,
        }
    }

    pub fn shown(&self) -> &str {
        match self {
            Cell::Text(t) | Cell::Number { shown: t, .. } => t,
        }
    }

    /// As a spreadsheet reads it: a decimal point, ten digits.
    fn plain(&self) -> String {
        match self {
            Cell::Number { value, .. } => {
                let digits = 9 - value.abs().max(1e-300).log10().floor() as i32;
                crate::command::number_text(*value, digits.clamp(0, 15) as usize)
            }
            // A text that a spreadsheet would run as a formula.
            Cell::Text(t) if t.starts_with(['=', '+', '-', '@']) && t.len() > 1 => {
                quoted(&format!("'{t}"))
            }
            Cell::Text(t) => quoted(t),
        }
    }
}

/// A list row of plain words.
pub fn text_row(text: String) -> ListRow {
    ListRow {
        key: "",
        items: Vec::new(),
        text: Some(text),
    }
}

fn quoted(t: &str) -> String {
    if t.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t.to_owned()
    }
}

/// `name (mm)`.
pub fn head(name: &str, f: &NumberFormat, q: Q) -> String {
    match f.result_suffix(q).trim_start() {
        "" => name.to_owned(),
        unit => format!("{name} ({unit})"),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub heads: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    /// The rows as a dialog lists them.
    pub fn list(&self) -> Vec<ListRow> {
        let row = |cells: &Vec<Cell>| {
            let texts: Vec<&str> = cells.iter().map(Cell::shown).collect();
            text_row(texts.join("\t"))
        };
        self.rows.iter().map(row).collect()
    }

    /// The first cell of each row that is `hidden` in brackets.
    pub fn with_marks(mut self, hidden: &[bool]) -> Table {
        for (row, _) in self.rows.iter_mut().zip(hidden).filter(|r| *r.1) {
            if let Some(cell) = row.first_mut() {
                *cell = Cell::text(format!("({})", cell.shown()));
            }
        }
        self
    }

    /// Decision: with a point in every number, whatever sign the person chose
    /// for the window: a file has to read the same on every computer.
    fn csv(&self) -> String {
        let heads: Vec<String> = self.heads.iter().map(|h| quoted(h)).collect();
        let mut out = heads.join(",") + "\r\n";
        for row in &self.rows {
            let cells: Vec<String> = row.iter().map(Cell::plain).collect();
            out += &(cells.join(",") + "\r\n");
        }
        out
    }

    /// Asks the front end where the table goes as a file.
    pub fn save(&self, name: &str) -> FileRequest {
        FileRequest::Export {
            name: name.to_owned(),
            extension: "csv",
            bytes: self.csv().into_bytes(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spreadsheet_reads_what_the_dialog_shows() {
        let f = NumberFormat::default();
        let table = Table {
            heads: vec!["Name".into(), head("Length", &f, Q::Length)],
            rows: vec![
                vec![Cell::text("Edge, long"), Cell::of(&f, Q::Length, 1.0 / 3.0)],
                vec![Cell::text("=1+1"), Cell::of(&f, Q::Length, -0.00025)],
                vec![Cell::text("-"), Cell::percent(0.125)],
            ],
        };
        let lines = table.csv();
        let lines: Vec<&str> = lines.split("\r\n").collect();
        assert_eq!(lines[0], "Name,Length (mm)");
        assert_eq!(lines[1], "\"Edge, long\",0.3333333333");
        assert_eq!(lines[2], "'=1+1,-0.00025");
        assert_eq!(lines[3], "-,12.5");
        assert_eq!(table.list()[2].text.as_deref(), Some("-\t12.5"));
    }
}
