// SPDX-License-Identifier: AGPL-3.0-or-later
//! A catalogue from the text of a table: pasted from a spreadsheet, or a
//! file with separators. The first line names the columns with their units;
//! what a column holds follows from its cells.

use super::{same, Catalogue, Cell, Column, Item, Kind, Role};
use super::{MAX_COLUMNS, MAX_ITEMS, MAX_NAME};
use kangal_base::csv;
use std::collections::BTreeMap;

/// The headers of the column that names the items; without one it is the
/// first.
const NAMES: [&str; 6] = ["name", "item", "model", "type", "designation", "size"];

/// What sheets write where a number is not known.
const NOTHING: [&str; 7] = ["", "-", "\u{2013}", "\u{2014}", "?", "n/a", "na"];

pub(super) fn is_nothing(cell: &str) -> bool {
    NOTHING.contains(&cell.trim().to_lowercase().as_str())
}

/// `Mass (g)` or `Mass [g]` as name and unit.
pub(super) fn head(header: &str) -> (&str, &str) {
    let header = header.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let inner = header.strip_suffix(close);
        if let Some((name, unit)) = inner.and_then(|h| h.rsplit_once(open)) {
            if !name.trim().is_empty() {
                return (name.trim(), unit.trim());
            }
        }
    }
    (header, "")
}

/// A name as it may stand on a port: one line, not too long.
pub(super) fn name(text: &str) -> Result<String, String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("a name is missing".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("'{name}' is longer than {MAX_NAME} characters"));
    }
    if name.contains(['`', '"']) {
        return Err(format!("'{name}': a name has no ` and no \""));
    }
    Ok(name)
}

/// What `cell` says in a column of `kind`; an error when it is no number.
pub(super) fn cell(text: &str, kind: Kind, separator: char) -> Result<Option<Cell>, String> {
    let text = text.trim();
    if text.is_empty() || (kind == Kind::Number && is_nothing(text)) {
        return Ok(None);
    }
    match kind {
        Kind::Text => Ok(Some(Cell::Text(text.to_owned()))),
        Kind::Number => {
            let v = csv::number(text, separator);
            let v = v.ok_or_else(|| format!("'{text}' is no number"))?;
            Ok(Some(Cell::Number(v)))
        }
    }
}

/// The columns and items of `text`.
pub fn from_text(text: &str) -> Result<Catalogue, String> {
    let separator = csv::separator(text);
    let found = csv::rows(text, separator);
    if let Some(line) = found.open_quote {
        return Err(format!("line {line}: a quote is not closed"));
    }
    let mut rows = found.rows.into_iter();
    let heads = rows.next().ok_or("the text holds no table")?.cells;
    let rows: Vec<csv::Row> = rows.collect();
    if rows.is_empty() {
        return Err(
            "the table has no items: its first line names the columns, each further one is an item"
                .into(),
        );
    }
    if heads.len() > MAX_COLUMNS || rows.len() > MAX_ITEMS {
        return Err(format!(
            "the table has {} items and {} columns; a catalogue has at most {MAX_ITEMS} and {MAX_COLUMNS}",
            rows.len(),
            heads.len()
        ));
    }
    let is_names = |h: &String| NAMES.iter().any(|n| same(n, h));
    let names = heads.iter().position(is_names).unwrap_or(0);
    let mut out = Catalogue::default();
    let mut from = Vec::new();
    for (i, h) in heads.iter().enumerate().filter(|(i, _)| *i != names) {
        // A column without anything, as spreadsheets leave them behind.
        let mut cells = rows.iter().filter_map(|r| r.cells.get(i));
        if h.is_empty() && cells.all(|c| c.is_empty()) {
            continue;
        }
        out.columns.push(column(h, i, &rows, separator)?);
        from.push(i);
    }
    for (i, c) in out.columns.iter().enumerate() {
        if out.columns[..i].iter().any(|o| same(&o.name, &c.name)) {
            return Err(format!("two columns are called '{}'", c.name));
        }
    }
    only_first_roles(&mut out);
    for row in &rows {
        let item = item(row, names, &from, &out.columns, heads.len(), separator);
        let item = item.map_err(|why| format!("line {}: {why}", row.line))?;
        out.items.push(item);
    }
    unlike(&out)?;
    Ok(out)
}

/// Column `i`, headed `header`: numbers when every cell with something in it
/// is one, unless its name says what it holds.
fn column(header: &str, i: usize, rows: &[csv::Row], separator: char) -> Result<Column, String> {
    let (own, unit) = head(header);
    let own = name(own).map_err(|why| format!("column {}: {why}", i + 1))?;
    let cells = rows.iter().filter_map(|r| r.cells.get(i));
    let mut known = cells.filter(|c| !is_nothing(c)).peekable();
    let has_none = known.peek().is_none();
    let are_numbers = known.all(|c| csv::number(c, separator).is_some());
    let kind = match Role::of_name(&own).map(Role::kind) {
        // An order number may be all digits, and may begin with 0.
        Some(Kind::Text) => Kind::Text,
        Some(Kind::Number) if are_numbers => Kind::Number,
        _ if has_none && unit.is_empty() => Kind::Text,
        _ if are_numbers => Kind::Number,
        _ => Kind::Text,
    };
    Ok(Column::new(&own, kind, unit))
}

/// A role belongs to the first column that has it.
fn only_first_roles(c: &mut Catalogue) {
    let mut seen = Vec::new();
    for role in c.columns.iter_mut().map(|c| &mut c.role) {
        if let Some(own) = *role {
            match seen.contains(&own) {
                true => *role = None,
                false => seen.push(own),
            }
        }
    }
}

fn item(
    row: &csv::Row,
    names: usize,
    from: &[usize],
    columns: &[Column],
    width: usize,
    separator: char,
) -> Result<Item, String> {
    if row.cells.len() > width {
        return Err(format!("{} cells under {width} headers", row.cells.len()));
    }
    let text = |i: usize| row.cells.get(i).map_or("", String::as_str);
    let cells = from.iter().zip(columns);
    let cells = cells.map(|(i, c)| cell(text(*i), c.kind, separator));
    Ok(Item {
        name: name(text(names))?,
        cells: cells.collect::<Result<_, _>>()?,
    })
}

/// Two items of one name could not be told apart.
fn unlike(c: &Catalogue) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    let twice = c.items.iter().find(|i| !seen.insert(i.name.to_lowercase()));
    match twice {
        Some(i) => Err(format!(
            "two items are called '{}': give each a name of its own",
            i.name
        )),
        None => Ok(()),
    }
}

/// The catalogue as text with `separator` between the cells.
pub fn to_text(c: &Catalogue, separator: char) -> String {
    let heads = c.columns.iter().map(Column::header);
    let heads: Vec<String> = std::iter::once("Name".to_owned()).chain(heads).collect();
    let mut out = csv::line(&heads, separator);
    for i in &c.items {
        let cells = i.cells.iter();
        let cells = cells.map(|c| c.as_ref().map_or_else(String::new, Cell::to_string));
        let row: Vec<String> = std::iter::once(i.name.clone()).chain(cells).collect();
        out += &csv::line(&row, separator);
    }
    out
}

/// What changed from `old` to `new`, in words: said when a file is read
/// again, for nothing changes in silence.
pub fn changes(old: &Catalogue, new: &Catalogue) -> String {
    // By name in order: there may be thousands.
    let names = |c: &Catalogue| -> BTreeMap<String, usize> {
        let named = c.items.iter().enumerate();
        named.map(|(i, own)| (own.name.to_lowercase(), i)).collect()
    };
    let (olds, news) = (names(old), names(new));
    let gone = olds.keys().filter(|n| !news.contains_key(*n));
    let added = news.keys().filter(|n| !olds.contains_key(*n));
    let mut values = 0;
    for (n, item) in new.items.iter().enumerate() {
        let Some(&o) = olds.get(&item.name.to_lowercase()) else {
            continue;
        };
        for (k, column) in new.columns.iter().enumerate() {
            let before = old.column(&column.name).and_then(|c| old.cell(o, c));
            values += usize::from(before != new.cell(n, k));
        }
    }
    let columns = |a: &Catalogue, b: &Catalogue| {
        let missing = a.columns.iter().filter(|c| b.column(&c.name).is_none());
        missing.count()
    };
    let counts = [
        (values, "changed values"),
        (added.count(), "new items"),
        (gone.count(), "items gone"),
        (columns(new, old), "new columns"),
        (columns(old, new), "columns gone"),
    ];
    let said = counts.iter().filter(|c| c.0 > 0);
    let said: Vec<String> = said.map(|(n, what)| format!("{what}: {n}")).collect();
    match said.is_empty() {
        true => "nothing changed".into(),
        false => said.join(", "),
    }
}
