// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of the plies and of the zones: their cells, and rows put in,
//! taken out and moved.

use crate::command::{Cell, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::layup::{Layup, ZoneRow};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_composite::Stack;

fn columns(keys: &[&str], lang: Lang) -> Vec<String> {
    keys.iter().map(|k| tr(lang, k).to_owned()).collect()
}

fn where_(contour: bool, rule: bool, lang: Lang) -> Cell {
    let key = match (contour, rule) {
        (true, _) => "cmp_within_contour",
        (_, true) => "cmp_by_rule",
        _ => "cmp_whole_surface",
    };
    Cell::text(tr(lang, key))
}

pub fn plies(data: &Layup, f: &NumberFormat, lang: Lang) -> Sheet {
    let names = || data.materials.iter().map(|m| m.name.clone());
    let row = |p: &crate::layup::PlyRow| {
        let material = data.materials.get(p.material);
        SheetRow::of(vec![
            Cell::typed(p.name.clone(), true),
            Cell::chosen(material.map_or("", |m| &m.name), names(), true),
            Cell::typed(p.angle.to_string(), true),
            where_(p.contour.is_some(), p.rule.is_some(), lang),
            Cell::typed(f.number(Q::Length, p.back), true),
            Cell::text(match (&p.cut, &p.cut_angles[..]) {
                (None, []) => "",
                _ => tr(lang, "cmp_cut_in_pieces"),
            }),
        ])
    };
    let heads = [
        "cmp_col_ply",
        "cmp_col_material",
        "cmp_col_angle",
        "cmp_col_where",
        "cmp_col_back",
        "cmp_col_cut",
    ];
    let mut columns = columns(&heads, lang);
    columns[4] = crate::table::head(&columns[4], f, Q::Length);
    Sheet {
        columns,
        rows: data.plies.iter().map(row).collect(),
    }
}

/// `by_table`: the laminates are read out of the table of plies.
pub fn zones(data: &Layup, by_table: bool, lang: Lang) -> Sheet {
    let row = |(n, z): (usize, &ZoneRow)| {
        SheetRow::of(vec![
            Cell::typed(z.name.clone(), true),
            match by_table {
                // The plies beside it end there.
                _ if z.strip.is_some() => Cell::text(tr(lang, "cmp_strip")),
                true => Cell::text(data.laminate_of(n).written(0)),
                false => Cell::typed(z.laminate.clone(), true),
            },
            match z.cell {
                Some(_) => Cell::text(tr(lang, "cmp_in_cell")),
                None => where_(z.contour.is_some(), z.rule.is_some(), lang),
            },
        ])
    };
    Sheet {
        columns: columns(&["cmp_col_zone", "cmp_col_laminate", "cmp_col_where"], lang),
        rows: data.zones.iter().enumerate().map(row).collect(),
    }
}

/// A name that no other row has.
pub(super) fn name(
    text: &str,
    others: impl Iterator<Item = String>,
) -> Result<String, &'static str> {
    let text = text.trim();
    let mut others = others;
    if text.is_empty() || others.any(|o| o == text) {
        return Err("err_cmp_name");
    }
    Ok(text.to_owned())
}

pub(super) fn angle(text: &str) -> Result<f64, &'static str> {
    let angle: Result<f64, _> = text.trim().trim_end_matches('°').parse();
    let angle = angle.ok().filter(|a| a.is_finite());
    angle.ok_or("err_cmp_number")
}

pub fn set_ply(
    data: &mut Layup,
    (row, column): (usize, usize),
    text: &str,
    f: &NumberFormat,
) -> Result<(), &'static str> {
    let others: Vec<String> = data.plies.iter().map(|p| p.name.clone()).collect();
    let others = others.into_iter().enumerate();
    let ply = data.plies.get_mut(row).ok_or("err_cmp_cell")?;
    match column {
        0 => ply.name = name(text, others.filter(|o| o.0 != row).map(|o| o.1))?,
        1 => {
            let found = data.materials.iter().position(|m| m.name == text.trim());
            ply.material = found.ok_or("err_cmp_cell")?;
        }
        2 => ply.angle = angle(text)?,
        4 => {
            let back = f.parse_quantity_over(Q::Length, text.trim(), ply.back);
            ply.back = back.map_err(|_| "err_cmp_number")?;
        }
        _ => return Err("err_cmp_cell"),
    }
    Ok(())
}

pub fn set_zone(
    data: &mut Layup,
    (row, column): (usize, usize),
    text: &str,
) -> Result<(), &'static str> {
    let others: Vec<String> = data.zones.iter().map(|z| z.name.clone()).collect();
    let others = others.into_iter().enumerate();
    let stacks = &data.stacks;
    let zone = data.zones.get_mut(row).ok_or("err_cmp_cell")?;
    match column {
        0 => zone.name = name(text, others.filter(|o| o.0 != row).map(|o| o.1))?,
        1 if zone.strip.is_some() => return Err("err_cmp_cell"),
        1 => {
            Stack::read_with(text, 0, stacks).map_err(|_| "err_cmp_written")?;
            zone.laminate = text.trim().to_owned();
        }
        _ => return Err("err_cmp_cell"),
    }
    Ok(())
}

/// Angles as they are typed: `0, 90`.
pub fn written(angles: &[f64]) -> String {
    let each: Vec<String> = angles.iter().map(f64::to_string).collect();
    each.join(", ")
}

pub fn angles(text: &str) -> Result<Vec<f64>, &'static str> {
    let parts = text.split([',', ';', ' ']).filter(|t| !t.is_empty());
    let read = parts.map(|t| t.trim_end_matches('°').parse::<f64>());
    let all: Vec<f64> = read
        .collect::<Result<_, _>>()
        .map_err(|_| "err_cmp_number")?;
    match all.iter().all(|a| a.is_finite()) {
        true => Ok(all),
        false => Err("err_cmp_number"),
    }
}

/// One more zone, with the laminate of the one before it, else that of the
/// plies.
pub fn add_zone(data: &mut Layup) {
    let laminate = match data.zones.last() {
        Some(z) => z.laminate.clone(),
        None if data.plies.is_empty() => "[45/-45/0/90]s".to_owned(),
        None => data.stack().written(0),
    };
    let taken = |n: &String| data.zones.iter().any(|z| z.name == *n);
    let mut names = (data.zones.len() + 1..).map(|n| format!("Zone.{n}"));
    data.zones.push(ZoneRow {
        name: names.find(|n| !taken(n)).unwrap_or_default(),
        laminate,
        ..ZoneRow::default()
    });
    // In the table the new zone begins as the one before it.
    let new = data.zones.len() - 1;
    for row in &mut data.table {
        if new == 0 || row.zones.contains(&(new - 1)) {
            row.zones.push(new);
        }
    }
}

/// Moves row `at` of `rows` one towards the surface or away from it; where it
/// is then.
pub fn moved<T>(rows: &mut [T], at: usize, up: bool) -> usize {
    let to = match up {
        true => at + 1,
        false => at.wrapping_sub(1),
    };
    if at < rows.len() && to < rows.len() {
        rows.swap(at, to);
        return to;
    }
    at
}
