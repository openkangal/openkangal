// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a hole table with what the shop needs of each hole, or one row
//! for each kind of hole.

use super::{find, tolerance_word, HoleHead, HoleSource, HoleSpec};
use crate::drafting_symbols::table::{Align, Growth, Table};
use crate::drafting_symbols::Style;
use crate::drawing::{CachedPrim, View};
use crate::drawing_annot::{hole_circles, hole_rows, HoleRow};
use crate::drawing_dim::GeomRef;
use glam::DVec2;
use kangal_kernel::brep::Solid;
use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

/// The columns of a table with sizes, after Hole, X and Y.
pub const DETAIL_COLUMNS: [&str; 5] = ["Diameter", "Depth", "Thread", "Fit", "Head"];
/// The first columns of a table by kind; [`DETAIL_COLUMNS`] follow.
pub const KIND_COLUMNS: [&str; 2] = ["Hole", "Count"];

/// What a hole table lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoleTableLook {
    /// Depth, thread, fit and head of each hole.
    #[serde(default, skip_serializing_if = "is_false")]
    pub details: bool,
    /// One row for all holes alike, with their number and no place.
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_kind: bool,
}

impl HoleTableLook {
    pub fn is_default(&self) -> bool {
        *self == HoleTableLook::default()
    }
}

/// The hole seen end on at `row`.
fn spec_of(v: &View, row: &HoleRow, holes: &[HoleSource]) -> Option<HoleSpec> {
    let r = GeomRef {
        edge: [0, 0],
        point: None,
        last: CachedPrim::Circle {
            center: row.center,
            radius: row.diameter / 2.0,
        },
        among: None,
        crossing: None,
    };
    let q = DVec2::from_array(row.center);
    find::at(holes, v, &r, q, None).map(|h| h.spec.clone())
}

/// Threads first, then by size.
fn order(a: &HoleSpec, b: &HoleSpec) -> std::cmp::Ordering {
    let thread = |s: &HoleSpec| s.thread.as_ref().map(|t| t.name.clone());
    let plain = |s: &HoleSpec| s.thread.is_none();
    (plain(a).cmp(&plain(b)))
        .then(a.diameter.total_cmp(&b.diameter))
        .then_with(|| thread(a).cmp(&thread(b)))
}

/// The holes view `v` of `solids` shows end on, as a table of `look` lists
/// them: with their data from `holes`, one letter for each kind.
pub fn filled(
    v: &View,
    solids: &[&Solid],
    holes: &[HoleSource],
    look: HoleTableLook,
) -> Vec<HoleRow> {
    let rows = hole_rows(&hole_circles(v, solids));
    if look.is_default() {
        return rows;
    }
    lettered(rows, |row| spec_of(v, row, holes))
}

fn lettered(rows: Vec<HoleRow>, spec: impl Fn(&HoleRow) -> Option<HoleSpec>) -> Vec<HoleRow> {
    let mut kinds: Vec<(HoleSpec, Vec<HoleRow>)> = Vec::new();
    for mut row in rows {
        let found = spec(&row).unwrap_or(HoleSpec {
            feature: String::new(),
            diameter: row.diameter,
            tolerance: Default::default(),
            depth: None,
            through: false,
            thread: None,
            head: None,
            count: 1,
        });
        row.hole = Some(found.clone());
        match kinds.iter_mut().find(|(k, _)| k.like(&found)) {
            Some((_, of)) => of.push(row),
            None => kinds.push((found, vec![row])),
        }
    }
    kinds.sort_by(|a, b| order(&a.0, &b.0));
    let mut out = Vec::new();
    for (i, (_, of)) in kinds.into_iter().enumerate() {
        let letter = crate::drawing::letter(i as u32 + 1);
        for (n, mut row) in of.into_iter().enumerate() {
            row.label = format!("{letter}{}", n + 1);
            out.push(row);
        }
    }
    out
}

/// The five cells of [`DETAIL_COLUMNS`].
fn cells(row: &HoleRow, words: &Style) -> [String; 5] {
    let diameter = format!("Ø{}", words.length(row.diameter));
    let Some(h) = &row.hole else {
        return [diameter, "-".into(), "-".into(), "-".into(), "-".into()];
    };
    let dash = |s: String| if s.is_empty() { "-".into() } else { s };
    let n = |v: f64| words.length(v);
    let angle = |a: f64| words.number(a, words.angle_precision);
    let depth = match (h.through, h.depth) {
        (true, _) => "through".into(),
        (_, Some(d)) => n(d),
        _ => String::new(),
    };
    let thread = h.thread.as_ref().map_or(String::new(), |t| {
        let left = if t.left { " LH" } else { "" };
        let deep = t
            .depth
            .map_or(String::new(), |d| format!(", {} deep", n(d)));
        format!("{}{left}{deep}", t.name)
    });
    let head = match h.head {
        None => String::new(),
        Some(HoleHead::Bore { diameter, depth }) => {
            format!("Ø{}, {} deep", n(diameter), n(depth))
        }
        Some(HoleHead::Sink { diameter, angle: a }) => format!("Ø{} x {}°", n(diameter), angle(a)),
        Some(HoleHead::Drill {
            diameter,
            depth,
            angle: a,
        }) => format!("Ø{}, {} deep, {}°", n(diameter), n(depth), angle(a)),
    };
    let fit = tolerance_word(&h.tolerance, words);
    [diameter, dash(depth), dash(thread), dash(fit), dash(head)]
}

/// The table of `rows` that `look` asks for, positions from `origin`.
pub(crate) fn table(look: HoleTableLook, origin: DVec2, rows: &[HoleRow], words: &Style) -> Table {
    let own: &[&str] = match look.by_kind {
        true => &KIND_COLUMNS,
        false => &["Hole", "X", "Y"],
    };
    let head = own.iter().chain(&DETAIL_COLUMNS).map(|s| s.to_string());
    let mut out: Vec<Vec<String>> = vec![head.collect()];
    let kind = |r: &HoleRow| {
        r.label
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .to_owned()
    };
    let mut at = 0;
    while let Some(r) = rows.get(at) {
        let mut line = Vec::new();
        if look.by_kind {
            let alike = rows[at..].iter().take_while(|o| kind(o) == kind(r)).count();
            line.extend([kind(r), alike.to_string()]);
            at += alike;
        } else {
            let c = DVec2::from_array(r.center) - origin;
            line.extend([r.label.clone(), words.length(c.x), words.length(c.y)]);
            at += 1;
        }
        line.extend(cells(r, words));
        out.push(line);
    }
    let columns = own.len() + DETAIL_COLUMNS.len();
    let mut align = vec![Align::Center; columns];
    if !look.by_kind {
        align[1] = Align::Right;
        align[2] = Align::Right;
    }
    Table {
        widths: vec![None; columns],
        align,
        rows: out,
        header: true,
        row_height: 0.0,
        growth: Growth::Down,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{tests::plain, HoleThread};
    use super::*;
    use crate::drawing_dim::StoredTolerance;

    /// A plate with four M8 and two holes of 10 H7: two rows, 4 and 2.
    #[test]
    fn one_row_for_each_kind_of_hole() {
        let row = |x: f64, diameter: f64| HoleRow {
            label: String::new(),
            center: [x, 0.0],
            diameter,
            hole: None,
        };
        let fit = HoleSpec {
            tolerance: StoredTolerance::Class {
                class: "H7".into(),
                values: false,
            },
            ..plain(10.0)
        };
        let tapped = HoleSpec {
            through: false,
            depth: Some(20.0),
            thread: Some(HoleThread {
                name: "M8".into(),
                left: false,
                depth: Some(16.0),
            }),
            ..plain(6.8)
        };
        let mut rows: Vec<_> = (0..2).map(|i| row(f64::from(i), 10.0)).collect();
        rows.extend((2..6).map(|i| row(f64::from(i), 6.8)));
        let of = |r: &HoleRow| Some(if r.diameter > 9.0 { &fit } else { &tapped }.clone());
        let rows = lettered(rows, of);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["A1", "A2", "A3", "A4", "B1", "B2"]);
        let look = HoleTableLook {
            by_kind: true,
            details: true,
        };
        let t = table(look, DVec2::ZERO, &rows, &Style::default());
        assert_eq!(
            t.rows[1..],
            [
                ["A", "4", "Ø6.8", "20", "M8, 16 deep", "-", "-"].map(String::from),
                ["B", "2", "Ø10", "through", "-", "H7", "-"].map(String::from),
            ]
        );
        let each = HoleTableLook {
            by_kind: false,
            details: true,
        };
        let t = table(each, DVec2::ZERO, &rows, &Style::default());
        assert_eq!((t.rows.len(), t.rows[0].len()), (7, 8));
    }
}
