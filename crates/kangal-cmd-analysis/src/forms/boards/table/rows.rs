// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of a board as rows of a table: their cells, a table pasted from
//! a spreadsheet, and parts read from a file.

use crate::analysis::{Filled, ItemId, LoadForm, Setting, Takes, BOARD_PART};
use crate::command::{Cell, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::import::idf::{BoardFile, Library};
use crate::table::head;
use crate::units::NumberFormat;

/// What the table shows: a board of many parts has too much for one width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Shown {
    #[default]
    Heat,
    Joints,
}

impl Shown {
    pub const ALL: [Shown; 2] = [Shown::Heat, Shown::Joints];
    pub const KEYS: &'static [&'static str] = &["ana_board_table_heat", "ana_board_table_joints"];

    fn ids(self) -> &'static [&'static str] {
        match self {
            Shown::Heat => &[
                "x", "y", "turned", "side", "length", "width", "height", "power", "to_board",
                "to_case", "hottest", "cooling", "filler", "sink", "runs", "on", "every", "store",
            ],
            Shown::Joints => &["joined", "expansion", "solder", "lead", "pad", "mass"],
        }
    }

    /// The columns behind that of the names.
    fn settings(self) -> impl Iterator<Item = &'static Setting> {
        let of = |id: &&str| BOARD_PART.settings.iter().find(move |s| s.id == *id);
        self.ids().iter().filter_map(of)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    /// Of a part that is there already.
    pub id: Option<ItemId>,
    pub name: String,
    pub part: Filled<LoadForm>,
}

/// How a cell is written and read.
#[derive(Clone, Debug)]
pub(super) struct Words {
    pub format: NumberFormat,
    pub lang: Lang,
}

fn cell(s: &Setting, v: f64, w: &Words) -> Cell {
    match s.takes {
        Takes::Number { quantity, .. } => Cell::typed(w.format.result_number(quantity, v), true),
        Takes::Choice { keys, .. } => {
            let names = keys.iter().map(|k| tr(w.lang, k));
            Cell::chosen(tr(w.lang, keys[v as usize]), names, true)
        }
        Takes::Count { .. } | Takes::Switch(_) => Cell::typed(v.to_string(), true),
        Takes::Table { .. } => Cell::typed("", false),
    }
}

/// What `text` says for setting `s`; `None` when it does not take it.
fn read(s: &Setting, text: &str, w: &Words) -> Option<f64> {
    let text = text.trim();
    match s.takes {
        Takes::Number { quantity, .. } => w.format.parse_quantity(quantity, text).ok(),
        Takes::Choice { ids, keys, .. } => {
            let is = |name: &str| name.eq_ignore_ascii_case(text);
            let own = keys.iter().zip(ids);
            let at = own
                .into_iter()
                .position(|(k, id)| is(tr(w.lang, k)) || is(id));
            at.map(|i| i as f64)
        }
        Takes::Count { .. } | Takes::Switch(_) => text.parse().ok(),
        Takes::Table { .. } => None,
    }
}

pub(super) fn sheet(rows: &[Row], shown: Shown, w: &Words) -> Sheet {
    let column = |s: &Setting| match s.quantity() {
        Some(q) => head(tr(w.lang, s.key), &w.format, q),
        None => tr(w.lang, s.key).to_owned(),
    };
    let name = std::iter::once(tr(w.lang, "ana_col_board_part").to_owned());
    let row = |r: &Row| {
        let own = shown
            .settings()
            .map(|s| cell(s, r.part.settings.get(s.id), w));
        SheetRow::of(
            std::iter::once(Cell::typed(r.name.clone(), true))
                .chain(own)
                .collect(),
        )
    };
    Sheet {
        columns: name.chain(shown.settings().map(column)).collect(),
        rows: rows.iter().map(row).collect(),
    }
}

const NOT_TAKEN: &str = "err_ana_board_cell";

/// The user typed `text` into a cell.
pub(super) fn set(
    rows: &mut [Row],
    shown: Shown,
    (row, column): (usize, usize),
    text: &str,
    w: &Words,
) -> Result<(), &'static str> {
    if column == 0 {
        let name = text.trim();
        let taken = |(i, r): (usize, &Row)| i != row && r.name == name;
        if name.is_empty() || rows.iter().enumerate().any(taken) {
            return Err("err_ana_board_name");
        }
        rows.get_mut(row).ok_or(NOT_TAKEN)?.name = name.to_owned();
        return Ok(());
    }
    let own = rows.get_mut(row).ok_or(NOT_TAKEN)?;
    let s = shown.settings().nth(column - 1).ok_or(NOT_TAKEN)?;
    let v = read(s, text, w).ok_or(NOT_TAKEN)?;
    own.part = own.part.with(s.id, v).ok_or(NOT_TAKEN)?;
    Ok(())
}

/// A name no row has: `base`, else with a number behind it.
pub(super) fn free_name(rows: &[Row], base: &str) -> String {
    let taken = |name: &str| rows.iter().any(|r| r.name == name);
    if !base.is_empty() && !taken(base) {
        return base.to_owned();
    }
    let base = if base.is_empty() { "U" } else { base };
    let mut all = (1..).map(|n| format!("{base}{n}"));
    all.find(|n| !taken(n)).unwrap_or_default()
}

/// Lines of a table in the order of the columns shown, their cells apart by
/// tabs or semicolons: a part of the same name is changed, any other is new. A
/// first line that is a heading is passed over, an empty cell changes nothing.
pub(super) fn paste(
    rows: &[Row],
    shown: Shown,
    text: &str,
    w: &Words,
) -> Result<Vec<Row>, &'static str> {
    let mut out = rows.to_vec();
    let lines = text.lines().filter(|l| !l.trim().is_empty());
    for (n, line) in lines.enumerate() {
        let apart = if line.contains('\t') { '\t' } else { ';' };
        let cells: Vec<&str> = line.split(apart).map(str::trim).collect();
        let name = cells[0];
        let known = out.iter().position(|r| r.name == name && !name.is_empty());
        let mut row = match known {
            Some(i) => out[i].clone(),
            None => Row {
                id: None,
                name: free_name(&out, name),
                part: Filled::usual(&BOARD_PART),
            },
        };
        let mut takes = || -> Option<()> {
            let own = cells[1..].iter().zip(shown.settings());
            for (text, s) in own.filter(|(text, _)| !text.is_empty()) {
                row.part = row.part.with(s.id, read(s, text, w)?)?;
            }
            Some(())
        };
        let taken = takes();
        match (taken, known) {
            (Some(()), Some(i)) => out[i] = row,
            (Some(()), None) => out.push(row),
            (None, _) if n == 0 && is_heading(&cells) => {}
            (None, _) => return Err("err_ana_board_line"),
        }
    }
    Ok(out)
}

/// Words alone, without a single number.
fn is_heading(cells: &[&str]) -> bool {
    let is_number = |c: &&str| c.replace(',', ".").parse::<f64>().is_ok();
    cells.len() > 1 && !cells.iter().any(is_number)
}

/// The parts of a board file, added to `rows` or put where the file has them;
/// what a library says of them goes into them too.
pub(super) fn of_file(rows: &[Row], board: &BoardFile, library: &Library) -> Vec<Row> {
    let mut out = rows.to_vec();
    for p in &board.placed {
        let known = out.iter().position(|r| r.name == p.name);
        let mut part = known.map_or(Filled::usual(&BOARD_PART), |i| out[i].part);
        let mut put = |id: &str, v: f64| {
            // A value no part can have leaves the usual one.
            if let Some(new) = part.with(id, v) {
                part = new;
            }
        };
        put("side", if p.below { 1.0 } else { 0.0 });
        put("turned", p.seen() % std::f64::consts::TAU);
        let shape = library.get(&p.kind);
        let at = shape.map_or(p.at, |s| p.middle(s));
        put("x", at.x);
        put("y", at.y);
        if let Some(shape) = shape {
            let size = shape.bounds[1] - shape.bounds[0];
            put("length", size.x);
            put("width", size.y);
            put("height", shape.height);
            for (id, v) in [
                ("power", shape.power),
                ("to_board", shape.to_board),
                ("to_case", shape.to_case),
            ] {
                if let Some(v) = v {
                    put(id, v);
                }
            }
        }
        match known {
            Some(i) => out[i].part = part,
            None => {
                let name = free_name(&out, &p.name);
                out.push(Row {
                    id: None,
                    name,
                    part,
                });
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
