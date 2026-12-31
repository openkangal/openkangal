// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two tables of the Hose dialog: its couplings, and the places the second
//! one goes to with what becomes of the hose there.

use crate::command::{number_text, Cell, Sheet, SheetRow};
use crate::commands::cable_bundle::tables::{direction, lines, mm, number, sheet, Refused};
use crate::hose::{Hose, HosePlace, Laid, Worked};

fn typed(text: impl Into<String>) -> Cell {
    Cell::typed(text.into(), true)
}

fn way(d: Option<[f64; 3]>) -> String {
    d.map_or_else(String::new, |d| d.map(mm).join("; "))
}

pub(super) fn ends(data: &Hose, worked: Option<&Worked>) -> Sheet {
    let drawn = worked.and_then(|w| w.laid.first());
    let mut rows = Vec::new();
    for (i, e) in data.ends.iter().enumerate() {
        let mut cells = vec![Cell::text((i + 1).to_string())];
        let found = drawn.map(|l| l.ends[i].to_array());
        cells.extend((0..3).map(|k| match (&e.place, found) {
            (None, _) => typed(mm(e.at[k])),
            (Some(_), Some(at)) => Cell::text(mm(at[k])),
            (Some(_), None) => Cell::text("picked"),
        }));
        cells.push(match e.direction {
            Some(_) => Cell::text("picked"),
            None => typed(way(e.along)),
        });
        cells.push(typed(way(e.up)));
        rows.push(SheetRow::of(cells));
    }
    let columns = ["Coupling", "x, mm", "y, mm", "z, mm", "Direction", "Mark"];
    sheet(&columns, rows)
}

/// The least radius, how tight it is, how far it is twisted.
fn told(laid: Option<&Laid>) -> [Cell; 3] {
    let Some(l) = laid else {
        return ["", "", ""].map(Cell::text);
    };
    let radius = match l.least.0 {
        r if r < 1e6 => number_text(r, 1),
        _ => "straight".into(),
    };
    let twisted = l.twisted.map(|t| number_text(t.to_degrees(), 1));
    [radius, number_text(l.tight, 3), twisted.unwrap_or_default()].map(Cell::text)
}

pub(super) fn places(data: &Hose, worked: Option<&Worked>) -> Sheet {
    let laid = |k: usize| worked.and_then(|w| w.laid.get(k));
    let mut first = vec![Cell::text("as drawn")];
    first.extend((0..5).map(|_| Cell::text("")));
    first.extend(told(laid(0)));
    let mut rows = vec![SheetRow::of(first)];
    for (i, p) in data.places.iter().enumerate() {
        let mut cells = vec![Cell::text((i + 1).to_string())];
        cells.extend(p.at.map(|v| typed(mm(v))));
        cells.push(typed(way(p.along)));
        cells.push(typed(way(p.up)));
        cells.extend(told(laid(i + 1)));
        rows.push(SheetRow::of(cells));
    }
    let mut last = vec![Cell::text((data.places.len() + 1).to_string())];
    last.extend((0..5).map(|_| typed("")));
    last.extend(told(None));
    rows.push(SheetRow::of(last));
    sheet(
        &[
            "Place of coupling 2",
            "x, mm",
            "y, mm",
            "z, mm",
            "Direction",
            "Mark",
            "Least radius, mm",
            "Distance / length",
            "Twisted by, \u{b0}",
        ],
        rows,
    )
}

pub(super) fn set_end(data: &mut Hose, (row, column): (usize, usize), text: &str) -> Refused {
    let end = data.ends.get_mut(row).ok_or("err_field_disabled")?;
    match column {
        1..=3 => end.at[column - 1] = number(text)?,
        4 => end.along = direction(text)?,
        5 => end.up = direction(text)?,
        _ => return Err("err_field_disabled"),
    }
    Ok(())
}

/// Row 0 is the hose as it is drawn.
pub(super) fn set_place(data: &mut Hose, (row, column): (usize, usize), text: &str) -> Refused {
    let row = row.checked_sub(1).ok_or("err_field_disabled")?;
    // A new one begins where the coupling is drawn.
    let usual = HosePlace {
        at: data.places.last().map_or(data.ends[1].at, |p| p.at),
        ..HosePlace::default()
    };
    let mut place = data.places.get(row).cloned().unwrap_or(usual);
    match column {
        1..=3 => place.at[column - 1] = number(text)?,
        4 => place.along = direction(text)?,
        5 => place.up = direction(text)?,
        _ => return Err("err_field_disabled"),
    }
    match data.places.get_mut(row) {
        Some(old) => *old = place,
        None => data.places.push(place),
    }
    Ok(())
}

/// Places from a spreadsheet: x, y, z, direction, mark.
pub(super) fn paste_places(data: &mut Hose, text: &str) -> Refused {
    let mut new = Hose {
        ends: data.ends.clone(),
        ..Hose::default()
    };
    for (row, cells) in lines(text, true).into_iter().enumerate() {
        for (k, cell) in cells.into_iter().enumerate() {
            set_place(&mut new, (row + 1, k + 1), cell)?;
        }
    }
    data.places = new.places;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_typed_and_pasted() {
        let mut data = Hose::default();
        set_end(&mut data, (1, 1), "250").unwrap();
        set_end(&mut data, (1, 4), "-z").unwrap();
        assert!(set_end(&mut data, (2, 1), "1").is_err());
        // Only the height is new.
        set_place(&mut data, (1, 3), "50").unwrap();
        assert_eq!(data.places[0].at, [250.0, 0.0, 50.0]);
        assert!(set_place(&mut data, (0, 1), "5").is_err());
        paste_places(&mut data, "x\ty\tz\tDirection\n200\t0\t0\t-z\n180\t0\t0").unwrap();
        assert_eq!(data.places.len(), 2);
        assert_eq!(data.places[0].along, Some([0.0, 0.0, -1.0]));
        assert_eq!(places(&data, None).rows.len(), 4);
    }
}
