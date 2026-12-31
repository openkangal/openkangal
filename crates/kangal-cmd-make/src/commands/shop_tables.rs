// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of the shop in its window: sheets in stock, measured bends,
//! dies and cutters, each a table to type into or to read out of a
//! spreadsheet; and the trial strip, that fills the row of a bend.

use crate::command::{number_text, Cell, Field, FieldValue, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::table::head;
use crate::units::{NumberFormat, Quantity as Q};
use crate::workshop::{Flaw, Legs, Remark, StampForm, Strip, Way};
use kangal_make::shop::{
    Column, Datum, Holds, Read, RowFlaw, ShopError, TableKind, Tables, WhyBad,
};

pub(super) const ROWS: &str = "f_make_rows";
const ADD: &str = "f_make_row_add";
const REMOVE: &str = "f_make_row_remove";
pub(super) const READ: &str = "f_make_rows_read";
const SAID: &str = "f_make_rows_said";
const BENDS: &str = "f_make_strip_bends";
const FLAT: &str = "f_make_strip_flat";
const LEGS: &str = "f_make_strip_legs";
const STRIP: &str = "f_make_strip_said";
const TAKE: &str = "f_make_strip_take";

/// How far a reading on a strip may be off, mm.
const READING: f64 = 0.05;

/// The table that is shown, and what was typed beside it.
pub struct ShownTable {
    pub kind: TableKind,
    row: Option<usize>,
    /// What came out of the last file.
    read: Option<Read>,
    bends: usize,
    flat: f64,
    legs: f64,
}

impl ShownTable {
    pub fn new(kind: TableKind) -> ShownTable {
        ShownTable {
            kind,
            row: None,
            read: None,
            bends: 1,
            flat: 0.0,
            legs: 0.0,
        }
    }

    /// The strip, bent as the chosen row says.
    fn strip(&self, tables: &Tables) -> Option<Strip> {
        if self.kind != TableKind::Bends {
            return None;
        }
        let b = tables.bends.get(self.row?)?;
        Some(Strip {
            thickness: b.thickness,
            radius: b.radius,
            angle: b.turn(),
            bends: self.bends,
            flat: self.flat,
            legs: self.legs,
            reading: READING,
        })
    }

    /// The rows of the window, those of the strip apart.
    pub fn fields(&self, tables: &Tables) -> [Vec<Field>; 2] {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let table = FieldValue::Table {
            rows: tables.len(self.kind),
            selected: self.row,
        };
        let mut out = vec![
            row(ROWS, table),
            button(ADD, true),
            button(REMOVE, self.row.is_some()),
            button(READ, true),
        ];
        if self.read.is_some() {
            out.push(row(SAID, FieldValue::Text));
        }
        let Some(strip) = self.strip(tables) else {
            return [out, Vec::new()];
        };
        let more = vec![
            row(
                BENDS,
                FieldValue::Integer {
                    value: self.bends as i64,
                    min: 1,
                    max: 50,
                },
            ),
            row(FLAT, FieldValue::Length(self.flat)),
            row(LEGS, FieldValue::Length(self.legs)),
            row(STRIP, FieldValue::Text),
            button(TAKE, strip.read().is_some()),
        ];
        [out, more]
    }

    pub fn select(&mut self, row: Option<usize>) {
        self.row = row;
    }

    pub fn set_field(&mut self, key: &str, value: &FieldValue) {
        match (key, value) {
            (BENDS, FieldValue::Integer { value, .. }) => {
                self.bends = (*value).clamp(1, 50) as usize;
            }
            (FLAT, FieldValue::Length(v)) => self.flat = *v,
            (LEGS, FieldValue::Length(v)) => self.legs = *v,
            _ => {}
        }
    }

    pub fn press(&mut self, tables: &mut Tables, key: &str) {
        match key {
            ADD => self.row = Some(tables.add(self.kind)),
            REMOVE => {
                if let Some(row) = self.row.take() {
                    tables.remove(self.kind, row);
                }
            }
            TAKE => {
                let read = self.strip(tables).and_then(|s| s.read());
                let row = self.row.and_then(|r| tables.bends.get_mut(r));
                if let (Some(read), Some(row)) = (read, row) {
                    row.way = Way::Deduction;
                    row.legs = Legs::Sharp;
                    // Closer than anyone measures.
                    row.value = (read.deduction * 1e6).round() / 1e6;
                }
            }
            _ => {}
        }
    }

    /// The text of a spreadsheet was read.
    pub fn take(&mut self, tables: &mut Tables, text: &str) {
        self.row = None;
        self.read = Some(tables.read_csv(self.kind, text));
    }

    pub fn text(&self, tables: &Tables, key: &str, f: &NumberFormat, lang: Lang) -> String {
        match key {
            SAID => self
                .read
                .as_ref()
                .map(|r| said(r, lang))
                .unwrap_or_default(),
            STRIP => {
                let read = self.strip(tables).and_then(|s| s.read());
                let Some(read) = read else {
                    return tr(lang, "make_strip_empty").to_owned();
                };
                let values = [
                    f.result(Q::Length, read.length),
                    f.result(Q::Length, read.deduction),
                    number_text(read.factor, 4),
                    number_text(read.open, 3),
                ];
                super::words::filled(tr(lang, "make_strip_said"), &values)
            }
            _ => String::new(),
        }
    }

    pub fn sheet(&self, tables: &Tables, f: &NumberFormat, lang: Lang) -> Sheet {
        let columns = self.kind.columns();
        let mut heads: Vec<String> = columns
            .iter()
            .map(|c| name(self.kind, c, f, lang))
            .collect();
        if self.kind == TableKind::Bends {
            heads.push("K".to_owned());
        }
        heads.push(tr(lang, "mkt_col_remark").to_owned());
        let rows = (0..tables.len(self.kind)).map(|row| {
            let mut cells: Vec<Cell> = (0..columns.len())
                .map(|c| cell(tables, self.kind, row, c, f, lang))
                .collect();
            if self.kind == TableKind::Bends {
                let k = tables.bends[row].factor().ok();
                cells.push(Cell::text(k.map(|k| number_text(k, 4)).unwrap_or_default()));
            }
            cells.push(Cell::text(remark(tables, self.kind, row, lang)));
            SheetRow::of(cells)
        });
        Sheet {
            columns: heads,
            rows: rows.collect(),
        }
    }

    /// The user typed into a cell.
    pub fn set_cell(
        &mut self,
        tables: &mut Tables,
        (row, column): (usize, usize),
        text: &str,
        f: &NumberFormat,
        lang: Lang,
    ) -> Result<(), &'static str> {
        let Some(holds) = tables.holds(self.kind, row, column) else {
            return Err("err_make_cell");
        };
        let old = tables.cell(self.kind, row, column);
        let new = typed(holds, old.as_ref(), text.trim(), f, lang)?;
        self.row = Some(row);
        match tables.set(self.kind, row, column, new) {
            true => Ok(()),
            false if holds == Holds::Text => Err("err_make_row_name"),
            false => Err("err_make_range"),
        }
    }
}

/// The name of a column with its unit.
fn name(kind: TableKind, column: &Column, f: &NumberFormat, lang: Lang) -> String {
    // The steps of a cutter are written as length by diameter.
    let key = match (kind, column.key) {
        (TableKind::TubeDies, "from") => "wall_from",
        (TableKind::TubeDies, "to") => "wall_to",
        (TableKind::Punches, "width") => "punch_width",
        (TableKind::Punches, "angle") => "punch_angle",
        (_, key) => key,
    };
    let word = tr(lang, &format!("mkt_col_{key}")).to_owned();
    match column.holds {
        Holds::Length | Holds::Lengths | Holds::Pairs => head(&word, f, Q::Length),
        Holds::Angle => head(&word, f, Q::Angle),
        _ => word,
    }
}

const WAYS: [(Way, &str); 3] = [
    (Way::Deduction, "mkt_way_deduction"),
    (Way::Length, "mkt_way_length"),
    (Way::Factor, "mkt_way_factor"),
];
const ENDS: [(Legs, &str); 2] = [
    (Legs::Sharp, "mkt_legs_sharp"),
    (Legs::Outermost, "mkt_legs_outermost"),
];

const FORMS: [(StampForm, &str); 8] = [
    (StampForm::Dimple, "sm_stamp_dimple"),
    (StampForm::Field, "sm_stamp_field"),
    (StampForm::Bead, "sm_stamp_bead"),
    (StampForm::Louvre, "sm_stamp_louvre"),
    (StampForm::Bridge, "sm_stamp_bridge"),
    (StampForm::Tab, "sm_stamp_tab"),
    (StampForm::Collar, "sm_stamp_collar"),
    (StampForm::PartWay, "sm_stamp_part_way"),
];

fn cell(
    tables: &Tables,
    kind: TableKind,
    row: usize,
    column: usize,
    f: &NumberFormat,
    lang: Lang,
) -> Cell {
    let length = |v: &f64| f.number(Q::Length, *v);
    let holds = tables.holds(kind, row, column);
    let shown = match tables.cell(kind, row, column) {
        None | Some(Datum::Number(None)) => String::new(),
        Some(Datum::Text(t)) => t,
        Some(Datum::Number(Some(v))) => match holds {
            Some(Holds::Angle) => f.number(Q::Angle, v.to_radians()),
            Some(Holds::Number) => f.number(Q::Real, v),
            _ => length(&v),
        },
        Some(Datum::Numbers(all)) => all.iter().map(length).collect::<Vec<_>>().join("; "),
        Some(Datum::Pairs(all)) => {
            let pair = |[a, b]: &[f64; 2]| format!("{} x {}", length(a), length(b));
            all.iter().map(pair).collect::<Vec<_>>().join("; ")
        }
        Some(Datum::Way(w)) => {
            let own = WAYS.iter().find(|o| o.0 == w).map_or("", |o| tr(lang, o.1));
            return Cell::chosen(own, WAYS.map(|o| tr(lang, o.1)), true);
        }
        Some(Datum::Legs(l)) => {
            let own = ENDS.iter().find(|o| o.0 == l).map_or("", |o| tr(lang, o.1));
            return Cell::chosen(own, ENDS.map(|o| tr(lang, o.1)), true);
        }
        Some(Datum::Form(l)) => {
            let own = FORMS
                .iter()
                .find(|o| o.0 == l)
                .map_or("", |o| tr(lang, o.1));
            return Cell::chosen(own, FORMS.map(|o| tr(lang, o.1)), true);
        }
    };
    Cell::typed(shown, true)
}

/// What was typed, as the column holds it.
fn typed(
    holds: Holds,
    old: Option<&Datum>,
    text: &str,
    f: &NumberFormat,
    lang: Lang,
) -> Result<Datum, &'static str> {
    let length = |t: &str| f.parse_quantity(Q::Length, t.trim());
    let parts = || text.split(';').filter(|p| !p.trim().is_empty());
    let number = "err_make_number";
    Ok(match holds {
        Holds::Text => Datum::Text(text.to_owned()),
        Holds::Length | Holds::Angle | Holds::Number if text.is_empty() => Datum::Number(None),
        Holds::Length | Holds::Angle | Holds::Number => {
            let was = match old {
                Some(Datum::Number(Some(v))) => *v,
                _ => 0.0,
            };
            Datum::Number(Some(match holds {
                Holds::Angle => {
                    let new = f.parse_quantity_over(Q::Angle, text, was.to_radians());
                    // A whole number of degrees stays one.
                    (new.map_err(|_| number)?.to_degrees() * 1e9).round() / 1e9
                }
                Holds::Number => f
                    .parse_quantity_over(Q::Real, text, was)
                    .map_err(|_| number)?,
                _ => f
                    .parse_quantity_over(Q::Length, text, was)
                    .map_err(|_| number)?,
            }))
        }
        Holds::Lengths => {
            let all: Result<Vec<f64>, _> = parts().map(length).collect();
            Datum::Numbers(all.map_err(|_| number)?)
        }
        Holds::Pairs => {
            let pair = |p: &str| {
                let (a, b) = p.split_once(['x', 'X', '×'])?;
                Some([length(a).ok()?, length(b).ok()?])
            };
            let all: Option<Vec<[f64; 2]>> = parts().map(pair).collect();
            Datum::Pairs(all.ok_or("err_make_pairs")?)
        }
        Holds::Way => {
            let own = WAYS
                .iter()
                .find(|o| tr(lang, o.1).eq_ignore_ascii_case(text));
            Datum::Way(own.ok_or("err_make_choice")?.0)
        }
        Holds::Legs => {
            let own = ENDS
                .iter()
                .find(|o| tr(lang, o.1).eq_ignore_ascii_case(text));
            Datum::Legs(own.ok_or("err_make_choice")?.0)
        }
        Holds::Form => {
            let own = FORMS
                .iter()
                .find(|o| tr(lang, o.1).eq_ignore_ascii_case(text));
            Datum::Form(own.ok_or("err_make_choice")?.0)
        }
    })
}

fn flaw_key(flaw: RowFlaw) -> &'static str {
    match flaw {
        RowFlaw::Size | RowFlaw::Bend(Flaw::Size) => "mkt_flaw_size",
        RowFlaw::Twice => "mkt_flaw_twice",
        RowFlaw::Bend(Flaw::Legs) => "mkt_flaw_legs",
        RowFlaw::Bend(Flaw::Factor) => "mkt_flaw_factor",
    }
}

/// What is wrong or odd about a row.
fn remark(tables: &Tables, kind: TableKind, row: usize, lang: Lang) -> String {
    let odd = || match (kind, tables.bends.get(row)?.remark()?) {
        (TableKind::Bends, Remark::High) => Some("mkt_remark_high"),
        (TableKind::Bends, Remark::Small) => Some("mkt_remark_small"),
        _ => None,
    };
    let key = tables.flaw(kind, row).map(flaw_key).or_else(odd);
    key.map_or_else(String::new, |k| tr(lang, k).to_owned())
}

/// What came out of a file, every line that did not by its number.
fn said(read: &Read, lang: Lang) -> String {
    let filled = |key: &str, values: &[String]| super::words::filled(tr(lang, key), values);
    let mut lines = vec![filled("make_rows_added", &[read.added.to_string()])];
    if !read.unknown.is_empty() {
        lines.push(filled("make_rows_unknown", &[read.unknown.join(", ")]));
    }
    lines.extend(read.bad.iter().map(|b| {
        let why = match &b.why {
            WhyBad::Cell(column) => filled("make_rows_cell", std::slice::from_ref(column)),
            WhyBad::Flaw(flaw) => tr(lang, flaw_key(*flaw)).to_owned(),
        };
        filled("make_rows_line", &[b.line.to_string(), why])
    }));
    lines.join("\n")
}

/// May the shop be kept with these tables?
pub fn check(tables: &Tables) -> Result<(), &'static str> {
    tables.is_sound().then_some(()).ok_or("err_make_row")
}

/// Why a shop file was not read.
pub fn file_fault(why: ShopError) -> &'static str {
    match why {
        ShopError::NotAShop => "err_make_shop_file",
        ShopError::Range("tables") => "err_make_shop_tables",
        ShopError::Range(_) => "err_make_shop_range",
    }
}
