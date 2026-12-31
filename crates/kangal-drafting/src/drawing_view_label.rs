// SPDX-License-Identifier: AGPL-3.0-or-later
//! The name of a view and its scale, below it (docs/design/
//! drawing-views.md, "The name of a view"): a place of its own, under
//! whatever is dimensioned there.

use crate::drawing::View;
use crate::drawing_dim::{dimension_strokes, Dimension};
use crate::drawing_dim_box::strokes_box;
use crate::drawing_view_room::{joined, meets, Rect};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_width;

/// The heights of the name and of the scale, paper mm, in a drawing without a
/// style.
const HEIGHTS: [f64; 2] = [3.5, 2.5];
/// How far below the view, or what is dimensioned under it, they stand.
const NAME_DOWN: f64 = 7.0;
const SCALE_DOWN: f64 = 11.0;
/// The room kept between the name and a dimension.
const CLEAR: f64 = 1.0;

/// The heights of the name and of the scale of view `v`, paper mm.
pub fn heights(v: &View) -> [f64; 2] {
    let k = crate::drawing_style::enlarged(v.drawn.as_ref());
    HEIGHTS.map(|h| h * k)
}

/// Where the name and the scale of a view are written: the middle of the
/// foot of each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Label {
    pub name: DVec2,
    pub scale: DVec2,
    /// The box around both.
    pub rect: Rect,
}

/// How far the name and the scale reach below what they stand under.
pub const DEPTH: f64 = SCALE_DOWN;

/// The label of `v` with its foot line `base`, centred at `x`.
fn at(v: &View, x: f64, base: f64) -> Label {
    let [name, scale] = v.label();
    let [high, low] = heights(v);
    let wide = text_width(&name, high).max(text_width(&scale, low));
    // Larger letters stand further apart, below the same line.
    let more = high / HEIGHTS[0];
    let down = NAME_DOWN - HEIGHTS[0] + high;
    let scale_down = down + (SCALE_DOWN - NAME_DOWN) * more;
    Label {
        name: DVec2::new(x, base - down),
        scale: DVec2::new(x, base - scale_down),
        rect: (
            DVec2::new(x - wide / 2.0, base - scale_down),
            DVec2::new(x + wide / 2.0, base - down + high),
        ),
    }
}

/// May dimension `d` of view `v`, whose edges fill `rect`, reach the name
/// below it? One that stands under the view does; beside it only where the
/// name is wider than the view.
pub fn may_meet(v: &View, rect: Rect, d: &Dimension) -> bool {
    v.to_sheet(d.at()).y < rect.0.y || {
        let own = at(v, 0.0, 0.0).rect;
        own.1.x - own.0.x > rect.1.x - rect.0.x
    }
}

/// The label of view `v`, whose edges fill `rect` of the sheet: centred
/// below it, and below every dimension that would run through it.
pub fn label(v: &View, rect: Rect) -> Label {
    let x = (rect.0.x + rect.1.x) / 2.0;
    let below: Vec<Rect> = (v.dimensions.iter())
        .filter(|d| may_meet(v, rect, d))
        .filter_map(|d| strokes_box(&dimension_strokes(v, d)))
        .collect();
    under(v, x, rect.0.y, &below)
}

/// The label below `base` and clear of the boxes `taken`.
pub fn under(v: &View, x: f64, base: f64, taken: &[Rect]) -> Label {
    let mut out = at(v, x, base);
    // Each pass goes below one box at least.
    for _ in 0..=taken.len() {
        let hit = taken.iter().filter(|t| meets(out.rect, **t, CLEAR));
        let Some(low) = hit.map(|t| t.0.y).reduce(f64::min) else {
            break;
        };
        out = at(v, x, low);
    }
    out
}

/// `rect` with the label of `v` below it, if it is shown.
pub fn with_label(v: &View, rect: Rect) -> Rect {
    if v.look.no_label {
        return rect;
    }
    joined(rect, label(v, rect).rect)
}
