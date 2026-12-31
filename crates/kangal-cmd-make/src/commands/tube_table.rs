// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of a bent tube, as it is listed and saved: a line for its start,
//! one for each corner with what the bending machine does there, one for its
//! end.

use super::judge::Facts;
use crate::i18n::{tr, Lang};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};

const HEADS: [(&str, Q); 9] = [
    ("make_col_x", Q::Length),
    ("make_col_y", Q::Length),
    ("make_col_z", Q::Length),
    ("make_col_push", Q::Length),
    ("make_col_turn", Q::Angle),
    ("make_col_bend", Q::Angle),
    ("make_col_set", Q::Angle),
    ("make_col_radius", Q::Length),
    ("make_col_outside", Q::Length),
];

/// `None`: the part is no tube.
pub(super) fn table(facts: &Facts, f: &NumberFormat, lang: Lang) -> Option<Table> {
    let Facts::Bent {
        table,
        bends,
        points,
        ..
    } = facts
    else {
        return None;
    };
    let none = || Cell::text("-");
    let of = |q: Q, v: Option<f64>| v.map_or_else(none, |v| Cell::of(f, q, v));
    let last = points.len().saturating_sub(1);
    let row = |(n, at): (usize, &Option<glam::DVec3>)| {
        let own = n.checked_sub(1).filter(|_| n < last);
        let bend = own.and_then(|i| Some((table.rows.get(i)?, bends.get(i)?)));
        let push = match bend {
            Some((r, _)) => Some(r.push),
            None => (n == last && n > 0).then_some(table.rest),
        };
        vec![
            Cell::text((n + 1).to_string()),
            of(Q::Length, at.map(|p| p.x)),
            of(Q::Length, at.map(|p| p.y)),
            of(Q::Length, at.map(|p| p.z)),
            of(Q::Length, push),
            of(Q::Angle, bend.map(|b| b.0.turn)),
            of(Q::Angle, bend.map(|b| b.0.angle)),
            of(Q::Angle, bend.map(|b| b.1.set)),
            of(Q::Length, bend.map(|b| b.0.radius)),
            of(Q::Length, bend.and_then(|b| b.1.walls).map(|w| w[0])),
        ]
    };
    let word = |key: &str| tr(lang, key).to_owned();
    let mut heads = vec![word("make_col_number")];
    heads.extend(HEADS.map(|(key, q)| head(&word(key), f, q)));
    Some(Table {
        heads,
        rows: points.iter().enumerate().map(row).collect(),
    })
}
