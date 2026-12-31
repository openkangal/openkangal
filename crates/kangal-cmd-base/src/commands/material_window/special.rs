// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of the special law in the material window: which law the material
//! follows, how it breaks by the state of stress, and every number and curve
//! these ask for (docs/design/special-laws.md).

use super::rows::table;
use super::values::{quality_of, quality_text, QUALITY_TEXTS};
use crate::command::{Cell, Field, FieldValue, Sheet, SheetRow};
use kangal_matdata::special::{curve_text, read_curve};
use kangal_matdata::{LawKind, LawNumber, Material, SpecialLaw};

type Refused = Result<(), &'static str>;

pub(super) const LAW: &str = "f_matw_law";
pub(super) const LAW_ROWS: &str = "f_matw_law_values";
pub(super) const BREAKS: &str = "f_matw_breaks";
pub(super) const BREAKS_ROWS: &str = "f_matw_breaks_values";

/// No law, then those of [`LawKind::ALL`].
const KEYS: &[&str] = &[
    "matw_law_none",
    "matw_law_drifting",
    "matw_law_direction",
    "matw_law_creep",
    "matw_law_speed",
    "matw_law_alloy",
    "matw_law_seal",
    "matw_law_foam",
    "matw_law_foam_round",
    "matw_law_apart",
    "matw_law_ground",
    "matw_law_concrete",
    "matw_law_iron",
    "matw_law_glass",
    "matw_law_heated",
    "matw_law_holes",
];
const _: () = assert!(KEYS.len() == LawKind::ALL.len() + 1);

/// Nothing, then those of [`LawKind::BREAKING`].
const BREAKS_KEYS: &[&str] = &[
    "matw_breaks_none",
    "matw_breaks_points",
    "matw_breaks_formula",
    "matw_breaks_plane",
];
const _: () = assert!(BREAKS_KEYS.len() == LawKind::BREAKING.len() + 1);

/// Which of the two tables of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Of {
    Law,
    Breaks,
}

impl Of {
    /// The choice, or the table, `key` belongs to.
    pub fn key(key: &str) -> Option<Of> {
        match key {
            LAW | LAW_ROWS => Some(Of::Law),
            BREAKS | BREAKS_ROWS => Some(Of::Breaks),
            _ => None,
        }
    }

    fn kinds(self) -> &'static [LawKind] {
        match self {
            Of::Law => &LawKind::ALL,
            Of::Breaks => &LawKind::BREAKING,
        }
    }

    fn own(self, m: &Material) -> Option<&SpecialLaw> {
        match self {
            Of::Law => m.special_law.as_ref(),
            Of::Breaks => m.breaking_by_state.as_ref(),
        }
    }

    fn place(self, m: &mut Material) -> &mut Option<SpecialLaw> {
        match self {
            Of::Law => &mut m.special_law,
            Of::Breaks => &mut m.breaking_by_state,
        }
    }
}

/// The column a value is typed into.
const VALUE: usize = 1;
/// The rows below those of the law.
const MARKS: usize = 2;

pub(super) fn fields(m: &Material, rows: [Option<usize>; 2]) -> Vec<Field> {
    let mut out = Vec::new();
    let both = [
        (Of::Law, LAW, LAW_ROWS, KEYS),
        (Of::Breaks, BREAKS, BREAKS_ROWS, BREAKS_KEYS),
    ];
    for ((of, key, table_key, options), row) in both.into_iter().zip(rows) {
        let law = of.own(m);
        let at = law.and_then(|l| of.kinds().iter().position(|k| *k == l.law));
        let selected = at.map_or(0, |k| k + 1);
        out.push(Field {
            key,
            value: FieldValue::Choice { options, selected },
        });
        if let Some(l) = law {
            let count = l.law.numbers().len() + l.law.curves().len() + MARKS;
            out.push(table(table_key, count, row));
        }
    }
    out
}

/// Another one was chosen: the numbers of the old one say nothing to it.
pub(super) fn choose(m: &mut Material, of: Of, selected: usize) -> Refused {
    let kind = selected.checked_sub(1).and_then(|k| of.kinds().get(k));
    let own = of.place(m);
    if own.as_ref().map(|l| l.law) != kind.copied() {
        *own = kind.map(|k| SpecialLaw::new(*k));
    }
    Ok(())
}

pub(super) fn sheet(m: &Material, of: Of, edit: bool) -> Sheet {
    let Some(law) = of.own(m) else {
        return Sheet::default();
    };
    let row = |name: &str, value: Cell, unit: String, says: String| {
        SheetRow::of(vec![
            Cell::text(name),
            value,
            Cell::text(unit),
            Cell::text(says),
        ])
    };
    let numbers = law.law.numbers().iter().map(|n| {
        let given = law.numbers.get(n.key);
        let says = match n.usual {
            Some(v) => format!("{}. Not given: {v}", n.says),
            None => n.says.to_owned(),
        };
        let text = given.map_or_else(String::new, LawNumber::text);
        row(n.label, Cell::typed(text, edit), n.unit.into(), says)
    });
    let curves = law.law.curves().iter().map(|c| {
        let given = law.curves.get(c.key);
        let text = given.map_or_else(String::new, |p| curve_text(p));
        let axes = format!("{}; {}", c.axes[0], c.axes[1]);
        row(c.label, Cell::typed(text, edit), axes, c.says.into())
    });
    let mut rows: Vec<SheetRow> = numbers.chain(curves).collect();
    let quality = quality_text(law.quality, &law.source);
    rows.push(row(
        "Quality",
        Cell::chosen(quality, QUALITY_TEXTS, edit),
        String::new(),
        "How far these numbers can be trusted".into(),
    ));
    rows.push(row(
        "Source",
        Cell::typed(law.source.as_str(), edit),
        String::new(),
        "The laboratory, the report, the paper".into(),
    ));
    Sheet {
        columns: ["Number", "Value", "Unit", "What it is"]
            .map(String::from)
            .to_vec(),
        rows,
    }
}

/// The user typed `text` into a cell. A number is `200`, or `200 at 20; 150
/// at 300` by the temperature in °C; a curve `0 0; 0.1 5; 0.2 20`.
pub(super) fn set(m: &mut Material, of: Of, (row, column): (usize, usize), text: &str) -> Refused {
    const NO_CELL: &str = "err_field_disabled";
    let law = of.place(m).as_mut().ok_or(NO_CELL)?;
    if column != VALUE {
        return Err(NO_CELL);
    }
    let (numbers, curves) = (law.law.numbers(), law.law.curves());
    let empty = text.trim().is_empty();
    if let Some(n) = numbers.get(row) {
        if empty {
            law.numbers.remove(n.key);
        } else {
            let value = LawNumber::read(text).ok_or("err_matw_law_number")?;
            law.numbers.insert(n.key.to_owned(), value);
        }
        return Ok(());
    }
    let row = row - numbers.len();
    if let Some(c) = curves.get(row) {
        if empty {
            law.curves.remove(c.key);
        } else {
            let points = read_curve(text).ok_or("err_matw_law_curve")?;
            law.curves.insert(c.key.to_owned(), points);
        }
        return Ok(());
    }
    match row - curves.len() {
        0 => law.quality = quality_of(text)?,
        1 => text.trim().clone_into(&mut law.source),
        _ => return Err(NO_CELL),
    }
    Ok(())
}
