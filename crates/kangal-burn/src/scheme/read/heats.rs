// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section THERMO: four lines of fixed columns for each gas, with its atoms, its band and
//! two times seven numbers, those of the upper band first.

use super::super::Species;
use super::{at, begins, number, Row, SchemeError};

/// Heats whose bands lie farther apart than this part of them are told.
pub(super) const ROUGH: f64 = 0.02;
/// Farther apart than this one of the digits is wrong.
const WRONG: f64 = 0.2;

/// Columns `from` to `to`, counted from 1.
fn columns(line: &str, from: usize, to: usize) -> &str {
    let end = to.min(line.len());
    line.get(from - 1..end).unwrap_or("")
}

/// The gases of `names` that have their heats here.
pub(super) fn read(
    rows: &[Row],
    elements: &[(String, f64)],
    names: &[(usize, String)],
) -> Result<Vec<Species>, SchemeError> {
    let mut out: Vec<Species> = Vec::new();
    let mut usual = [300.0, 1000.0, 5000.0];
    let mut rows = rows.iter();
    while let Some(row) = rows.next() {
        let line = row.raw;
        if !line.is_ascii() {
            // Its columns cannot be counted.
            return Err(at(row.n, "a letter that such files do not have"));
        }
        let first = row.text().split_whitespace().next().unwrap_or("");
        if begins(first).is_some() {
            continue;
        }
        // The usual bands stand behind the head.
        let three: Vec<f64> = row.text().split_whitespace().map_while(number).collect();
        if let ([low, meet, high], true) = (&three[..], number(first).is_some()) {
            usual = [*low, *meet, *high];
            continue;
        }
        if columns(line, 80, 80) != "1" {
            return Err(at(
                row.n,
                "the first line of the heats of a gas ends with a 1 in column 80",
            ));
        }
        let mut next = |k: usize| -> Result<[f64; 5], SchemeError> {
            let row = rows
                .next()
                .ok_or_else(|| at(row.n, format!("the heats of {first} break off")))?;
            if columns(row.raw, 80, 80).parse() != Ok(k) {
                return Err(at(
                    row.n,
                    format!("line {k} of the heats of {first} ends with a {k} in column 80"),
                ));
            }
            let mut five = [0.0; 5];
            for (i, v) in five.iter_mut().enumerate() {
                let text = columns(row.raw, 15 * i + 1, 15 * i + 15).trim();
                // The last line has four numbers, some files a blank more.
                if k == 4 && i == 4 {
                    break;
                }
                *v = number(text).ok_or_else(|| {
                    at(
                        row.n,
                        format!("{text:?} is no number (the heats of {first})"),
                    )
                })?;
            }
            Ok(five)
        };
        let (a, b, c) = (next(2)?, next(3)?, next(4)?);
        let name = first.to_ascii_uppercase();
        let is_asked = names.iter().any(|n| n.1 == name);
        if !is_asked || out.iter().any(|g| g.name == name) {
            continue;
        }
        let phase = columns(line, 45, 45);
        if !phase.eq_ignore_ascii_case("G") {
            return Err(at(row.n, format!("{name} is no gas (column 45)")));
        }
        let mut atoms = vec![0.0; elements.len()];
        for from in [25, 30, 35, 40, 74] {
            let own = columns(line, from, from + 1).trim().to_ascii_uppercase();
            let count = columns(line, from + 2, from + 4).trim();
            let count = number(count).unwrap_or(0.0);
            if own.is_empty() || own == "0" || count == 0.0 {
                continue;
            }
            let place = elements.iter().position(|e| e.0 == own);
            let place = place.ok_or_else(|| {
                at(
                    row.n,
                    format!("{name} has the element {own}, which ELEMENTS does not name"),
                )
            })?;
            atoms[place] += count;
        }
        let band =
            |from: usize, to: usize, usual: f64| number(columns(line, from, to)).unwrap_or(usual);
        let g = Species {
            mass: atoms.iter().zip(elements).map(|(n, e)| n * e.1).sum(),
            atoms,
            lowest: band(46, 55, usual[0]),
            highest: band(56, 65, usual[2]),
            meet: band(66, 73, usual[1]),
            hot: [a[0], a[1], a[2], a[3], a[4], b[0], b[1]],
            cold: [b[2], b[3], b[4], c[0], c[1], c[2], c[3]],
            name,
        };
        if !(g.mass > 0.0) {
            return Err(at(
                row.n,
                format!("{} has no atoms (columns 25 to 44)", g.name),
            ));
        }
        if !(g.lowest < g.highest && (g.lowest..=g.highest).contains(&g.meet)) {
            return Err(at(
                row.n,
                format!("the band of the heats of {} makes no sense", g.name),
            ));
        }
        if seam(&g) > WRONG {
            return Err(at(
                row.n,
                format!(
                    "the two bands of the heats of {} do not meet at {:.0} K: one of their \
                     numbers is wrong",
                    g.name, g.meet
                ),
            ));
        }
        out.push(g);
    }
    Ok(out)
}

/// How far the two bands are apart where they meet: the worst of heat capacity, enthalpy and
/// entropy, over the size of the capacity.
pub(super) fn seam(g: &Species) -> f64 {
    let t = g.meet;
    let below = Species {
        // The same numbers above as below.
        hot: g.cold,
        ..g.clone()
    };
    let size = g.heat_capacity(t).abs().max(crate::R);
    let apart = [
        (g.heat_capacity(t) - below.heat_capacity(t)).abs(),
        (g.enthalpy(t) - below.enthalpy(t)).abs() / t,
        crate::R * (g.free(t) - below.free(t)).abs(),
    ];
    apart.into_iter().fold(0.0, kangal_field::larger) / size
}
