// SPDX-License-Identifier: AGPL-3.0-or-later
//! The point table of a drawing (docs/design/drafting.md, "Point table"):
//! the coordinates of vertices of a view, found again when the view is
//! projected, each tagged in the view with the label of its row.

use crate::drafting_symbols::table::{Align, Growth, Table};
use crate::drafting_symbols::{text, Style};
use crate::drawing::{View, ViewCache};
use crate::drawing_dim::GeomRef;
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, Stroke};
use serde::{Deserialize, Serialize};

/// The column titles of a point table.
pub const POINT_COLUMNS: [&str; 3] = ["Point", "X", "Y"];

/// One row of a point table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointRow {
    /// `P1`, `P2`, ...
    pub label: String,
    pub point: GeomRef,
    /// The vertex was not found when the view was last projected.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

/// Looks the vertices of `rows` up in `cache` again.
pub fn refresh(rows: &mut [PointRow], cache: &ViewCache) {
    for r in rows {
        r.lost = !r.point.resolve(cache);
    }
}

/// The table of `rows`, measured from `origin` (view plane), its lengths
/// written with `style`.
pub fn table(origin: DVec2, rows: &[PointRow], style: &Style) -> Table {
    let mut out = vec![POINT_COLUMNS.iter().map(|s| s.to_string()).collect()];
    for r in rows {
        let at = r.point.point() - origin;
        out.push(vec![
            r.label.clone(),
            style.length(at.x),
            style.length(at.y),
        ]);
    }
    Table {
        widths: vec![Some(15.0), Some(22.0), Some(22.0)],
        align: vec![Align::Center, Align::Right, Align::Right],
        rows: out,
        header: true,
        row_height: 0.0,
        growth: Growth::Down,
    }
}

/// The labels beside their points in view `v`, sheet mm.
pub fn tags(v: &View, rows: &[PointRow]) -> Vec<Stroke> {
    let style = crate::drawing_style::notes(v.drawn.as_ref());
    let off = DVec2::splat(style.text_gap);
    let tag = |r: &PointRow| {
        let at = v.to_sheet(r.point.point()) + off;
        let height = style.small_height();
        text(at, height, 0.0, Anchor::BottomLeft, &r.label, style.thin)
    };
    rows.iter().map(tag).collect()
}
