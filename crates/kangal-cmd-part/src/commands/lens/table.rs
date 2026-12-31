// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a lens as a table that is typed into: a row for each surface.

use crate::command::{Cell, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::lens::optics::glass::{glass, glasses, LINE_D};
use crate::lens::optics::lens::rows::{medium, LensRow, Row};
use crate::units::{NumberFormat, Quantity as Q};

const COLUMNS: [&str; 8] = [
    "lens_surface",
    "lens_radius",
    "lens_distance",
    "lens_glass",
    "lens_index",
    "lens_abbe",
    "lens_diameter",
    "lens_conic",
];
const CELL: &str = "err_lens_cell";
const NUMBER: &str = "err_lens_number";
/// What a glass by its numbers starts as.
const START: (f64, f64) = (1.5168, 64.17);

/// Decimals of radii and distances at least: a lens is made finer than most
/// parts.
const DECIMALS: usize = 4;

/// The format of the numbers of the table.
pub fn format(own: NumberFormat) -> NumberFormat {
    let decimals = own.decimals(Q::Length).max(DECIMALS);
    own.with_decimals(decimals)
}

/// Index and Abbe number of a glass given by them.
fn numbers(name: &str) -> Option<(f64, f64)> {
    let (index, abbe) = name.split_once('/')?;
    Some((index.trim().parse().ok()?, abbe.trim().parse().ok()?))
}

fn by_numbers((index, abbe): (f64, f64)) -> String {
    format!("{index}/{abbe}")
}

fn cells(at: usize, r: &Row, f: &NumberFormat, lang: Lang) -> Vec<Cell> {
    let length = |v: f64| Cell::typed(f.number(Q::Length, v), true);
    let own = numbers(&r.glass);
    let shown = match (&own, glass(&r.glass)) {
        (Some(_), _) => tr(lang, "lens_by_numbers"),
        (None, Some(g)) => g.name,
        (None, None) if r.has_glass() => r.glass.as_str(),
        (None, None) => tr(lang, "lens_air"),
    };
    let mut options = vec![tr(lang, "lens_air")];
    options.extend(glasses().iter().map(|g| g.name));
    options.push(tr(lang, "lens_by_numbers"));
    let optical = own.or_else(|| {
        let m = medium(&r.glass).ok().filter(|_| r.has_glass())?;
        Some((m.index(LINE_D).ok()?, m.abbe().ok()?))
    });
    let number = |v: Option<f64>, decimals: usize| {
        let text = v.map_or_else(String::new, |v| format!("{v:.decimals$}"));
        Cell::typed(text, own.is_some())
    };
    vec![
        Cell::text(format!("{}", at + 1)),
        length(r.radius),
        length(r.distance),
        Cell::chosen(shown, options, true),
        number(optical.map(|o| o.0), 5),
        number(optical.map(|o| o.1), 2),
        length(r.diameter),
        Cell::typed(format!("{}", r.conic), true),
    ]
}

pub fn sheet(row: &LensRow, f: &NumberFormat, lang: Lang) -> Sheet {
    let rows = row.rows.iter().enumerate();
    Sheet {
        columns: COLUMNS.iter().map(|c| tr(lang, c).to_owned()).collect(),
        rows: rows
            .map(|(k, r)| SheetRow::of(cells(k, r, f, lang)))
            .collect(),
    }
}

fn plain(text: &str) -> Result<f64, &'static str> {
    let v: f64 = text.replace(',', ".").parse().map_err(|_| NUMBER)?;
    v.is_finite().then_some(v).ok_or(NUMBER)
}

/// Takes what was typed; on refusal the row stays as it was.
pub fn set(
    row: &mut LensRow,
    (at, column): (usize, usize),
    text: &str,
    f: &NumberFormat,
    lang: Lang,
) -> Result<(), &'static str> {
    let old = row.rows.get_mut(at).ok_or(CELL)?;
    let text = text.trim();
    let length = |now: f64| {
        f.parse_quantity_over(Q::Length, text, now)
            .map_err(|_| NUMBER)
    };
    let mut new = old.clone();
    match (column, numbers(&old.glass)) {
        (1, _) => new.radius = length(old.radius)?,
        (2, _) => new.distance = length(old.distance)?,
        (3, own) => {
            new.glass = if text == tr(lang, "lens_by_numbers") {
                own.map_or_else(|| by_numbers(START), by_numbers)
            } else if text == tr(lang, "lens_air") {
                String::new()
            } else {
                medium(text).map_err(|_| "err_lens_glass")?;
                glass(text).map_or(text, |g| g.name).to_owned()
            }
        }
        (4, Some((_, abbe))) => new.glass = by_numbers((plain(text)?, abbe)),
        (5, Some((index, _))) => new.glass = by_numbers((index, plain(text)?)),
        (6, _) => new.diameter = length(old.diameter)?,
        (7, _) => new.conic = plain(text)?,
        _ => return Err(CELL),
    }
    medium(&new.glass).map_err(|_| "err_lens_glass")?;
    if new.distance < 0.0 || new.diameter <= 0.0 {
        return Err("err_lens_value");
    }
    *old = new;
    Ok(())
}

/// A new surface after `at`: a flat one, as wide, with air behind it.
pub(super) fn insert(row: &mut LensRow, at: usize) -> usize {
    let at = at.min(row.rows.len().saturating_sub(1));
    let wide = row.rows.get(at).map_or(10.0, |r| r.diameter);
    let new = (at + 1).min(row.rows.len());
    row.rows.insert(new, Row::new(0.0, 2.0, "", wide));
    if row.stop >= new {
        row.stop += 1;
    }
    new
}

pub(super) fn remove(row: &mut LensRow, at: usize) {
    // Two surfaces are the least a lens has.
    if at < row.rows.len() && row.rows.len() > 2 {
        row.rows.remove(at);
        if row.stop > at || row.stop == row.rows.len() {
            row.stop -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stop_stays_at_its_surface() {
        let mut row = LensRow::three_lenses();
        let radius = row.rows[2].radius;
        assert_eq!(insert(&mut row, 0), 1);
        assert_eq!(row.rows[row.stop].radius, radius);
        remove(&mut row, 1);
        assert_eq!(row, LensRow::three_lenses());
        let mut two = LensRow::single();
        remove(&mut two, 0);
        assert_eq!(two.rows.len(), 2);
    }
}
