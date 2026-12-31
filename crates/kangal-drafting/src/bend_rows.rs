// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of bends of an unfolded view (docs/design/drawing-parts.md,
//! "Table of bends"): a row for each bend line with its number, which is
//! written beside the line too.

use crate::drafting_symbols::table::{Align, Growth, Table};
use crate::drafting_symbols::{text, Style};
use crate::drawing::{BendNote, CachedPrim, View};
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, Stroke};
use serde::{Deserialize, Serialize};

pub const COLUMNS: [&str; 5] = ["Bend", "Direction", "Angle", "Inner radius", "Length"];

/// One row: a bend line as it was last found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendRow {
    /// Where the number stands, in the view's plane, mm.
    pub at: [f64; 2],
    /// Of the line, mm.
    pub length: f64,
    pub note: BendNote,
}

/// The bends view `v` shows, in the order of the bends of the part.
pub fn rows(v: &View) -> Vec<BendRow> {
    let of = |m: &crate::drawing::CachedMark| {
        let note = m.bend?;
        let ends = m.lines.iter().filter_map(|l| match l {
            CachedPrim::Line { a, b } => Some([a, b].map(|p| DVec2::from_array(*p))),
            _ => None,
        });
        let ends: Vec<_> = ends.collect();
        let first = ends.first()?;
        // A quarter along the line: what is bent is written in its middle.
        Some(BendRow {
            at: first[0].lerp(first[1], 0.25).to_array(),
            length: ends.iter().map(|[a, b]| a.distance(*b)).sum(),
            note,
        })
    };
    v.cache.marks.iter().filter_map(of).collect()
}

pub fn table(rows: &[BendRow], style: &Style) -> Table {
    let mut out = vec![COLUMNS.iter().map(|s| s.to_string()).collect()];
    for (k, r) in rows.iter().enumerate() {
        out.push(vec![
            (k + 1).to_string(),
            if r.note.up { "Up" } else { "Down" }.into(),
            format!("{}\u{b0}", (r.note.angle * 100.0).round() / 100.0),
            style.length(r.note.radius),
            style.length(r.length),
        ]);
    }
    Table {
        widths: vec![Some(14.0), Some(20.0), Some(18.0), Some(24.0), Some(20.0)],
        align: vec![
            Align::Center,
            Align::Left,
            Align::Right,
            Align::Right,
            Align::Right,
        ],
        rows: out,
        header: true,
        row_height: 0.0,
        growth: Growth::Down,
    }
}

/// The numbers beside the bend lines of `v`, on the sheet.
pub fn tags(v: &View, rows: &[BendRow]) -> Vec<Stroke> {
    let style = crate::drawing_style::notes(v.drawn.as_ref());
    let off = DVec2::splat(style.text_gap);
    let tag = |(k, r): (usize, &BendRow)| {
        let at = v.to_sheet(DVec2::from_array(r.at)) + off;
        let said = format!("({})", k + 1);
        let height = style.small_height();
        text(at, height, 0.0, Anchor::BottomLeft, &said, style.thin)
    };
    rows.iter().enumerate().map(tag).collect()
}
