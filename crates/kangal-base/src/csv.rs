// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables as text, the way spreadsheets write and copy them: one line for
//! each row, a comma, a semicolon or a tab between the cells, and cells in
//! double quotes where they hold one of these (RFC 4180). The one reader of
//! such text in the program; what the cells mean is for its callers.

/// A row and the line it begins on, from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

/// What a text holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    /// Lines without any text are left out.
    pub rows: Vec<Row>,
    /// The line of a quote that is never closed; the last cell then holds
    /// all that follows it.
    pub open_quote: Option<usize>,
}

/// `text` without the mark some programs begin a file with.
pub fn unmarked(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The separator of `text`, by its first line: a tab, else a semicolon, else
/// a comma. One within quotes is none.
pub fn separator(text: &str) -> char {
    let first = unmarked(text).lines().find(|l| !l.trim().is_empty());
    let mut quoted = false;
    let mut found = None;
    for c in first.unwrap_or_default().chars() {
        match c {
            '"' => quoted = !quoted,
            '\t' if !quoted => return '\t',
            ';' if !quoted => found = Some(';'),
            _ => {}
        }
    }
    found.unwrap_or(',')
}

/// The rows of `text`. A quote within quotes is written twice; a cell in
/// quotes may hold separators and line breaks. Spaces around a cell are cut
/// off.
pub fn rows(text: &str, separator: char) -> Rows {
    let mut out = Rows::default();
    let mut row = Row {
        line: 1,
        cells: Vec::new(),
    };
    let mut cell = String::new();
    // The line of the quote that is open.
    let mut open: Option<usize> = None;
    let mut line = 1;
    let mut chars = unmarked(text).chars().peekable();
    let end = |row: &mut Row, cell: &mut String, out: &mut Rows| {
        row.cells.push(std::mem::take(cell).trim().to_owned());
        let cells = std::mem::take(&mut row.cells);
        if cells.iter().any(|c| !c.is_empty()) {
            out.rows.push(Row {
                line: row.line,
                cells,
            });
        }
    };
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        }
        match c {
            '"' if open.is_some() && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if open.is_some() => open = None,
            c if open.is_some() => cell.push(c),
            // Elsewhere in a cell it is a sign like any other: 3/4".
            '"' if cell.trim().is_empty() => {
                cell.clear();
                open = Some(line);
            }
            '\n' => {
                end(&mut row, &mut cell, &mut out);
                row.line = line;
            }
            '\r' => {}
            c if c == separator => row.cells.push(std::mem::take(&mut cell).trim().to_owned()),
            c => cell.push(c),
        }
    }
    end(&mut row, &mut cell, &mut out);
    out.open_quote = open;
    out
}

/// A number as spreadsheets write it. Where the cells are not separated by
/// commas, a comma may be the decimal one.
pub fn number(cell: &str, separator: char) -> Option<f64> {
    let cell = cell.trim();
    let is_decimal = separator != ',' && !cell.contains('.') && cell.matches(',').count() == 1;
    let found = match is_decimal {
        true => cell.replace(',', ".").parse::<f64>(),
        false => cell.parse::<f64>(),
    };
    found.ok().filter(|v| v.is_finite())
}

/// `cell` as it is written between separators: in quotes where it needs
/// them.
pub fn quoted(cell: &str, separator: char) -> String {
    let needs = |c: char| c == separator || matches!(c, '"' | '\n' | '\r');
    match cell.contains(needs) {
        true => format!("\"{}\"", cell.replace('"', "\"\"")),
        false => cell.to_owned(),
    }
}

/// One line of a table, with its end.
pub fn line<T: AsRef<str>>(cells: &[T], separator: char) -> String {
    let cells: Vec<String> = cells
        .iter()
        .map(|c| quoted(c.as_ref(), separator))
        .collect();
    cells.join(&separator.to_string()) + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str) -> Vec<Vec<String>> {
        let found = rows(text, separator(text));
        assert_eq!(found.open_quote, None);
        found.rows.into_iter().map(|r| r.cells).collect()
    }

    #[test]
    fn the_first_line_says_what_separates_the_cells() {
        assert_eq!(separator("a,b;c\td"), '\t');
        assert_eq!(separator("\n\"a;b\",c"), ',');
        assert_eq!(separator("a, b; c"), ';');
        assert_eq!(cells("a;b\n1,5;2"), [["a", "b"], ["1,5", "2"]]);
    }

    #[test]
    fn quotes_hold_separators_line_breaks_and_quotes() {
        let text = "\u{feff}name,note\r\n\r\nM6,\"plain, \"\"long\"\"\nsecond line\"\n";
        assert_eq!(
            cells(text),
            [["name", "note"], ["M6", "plain, \"long\"\nsecond line"]]
        );
        assert_eq!(cells("size,d\n3/4\",19.05\n")[1], ["3/4\"", "19.05"]);
        let all = rows("a,b\nc,\"d\ne", ',');
        assert_eq!(all.open_quote, Some(2));
    }

    #[test]
    fn a_row_knows_its_line() {
        let all = rows("a\n\n\"b\nc\"\nd", ',').rows;
        assert_eq!(all.iter().map(|r| r.line).collect::<Vec<_>>(), [1, 3, 5]);
    }

    #[test]
    fn what_is_written_reads_the_same() {
        let row = ["a,b", "c\"d", "e\nf", "g"];
        assert_eq!(cells(&line(&row, ',')), [row]);
    }

    #[test]
    fn a_comma_is_decimal_only_where_it_separates_nothing() {
        assert_eq!(number("1,5", ';'), Some(1.5));
        assert_eq!(number(" 1.5 ", ','), Some(1.5));
        assert_eq!(number("1,250.5", ';'), None);
        assert_eq!(number("nan", ','), None);
        assert_eq!(number("", ','), None);
    }
}
