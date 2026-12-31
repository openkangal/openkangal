// SPDX-License-Identifier: AGPL-3.0-or-later
//! The views a Front View can make along with itself (docs/design/
//! drafting.md, "Views"): which ones, and the scale at which they all go on
//! the sheet (`view_arrange` gives them their places). And the front view
//! that looks as a named view of the 3D does.

use crate::drawing::{Direction, DrawingSheet, Projection};
use crate::drawing_source::KeptView;
use crate::drawing_view::{self as dv, GAP, LABEL_SPACE};
use glam::{DVec2, DVec3};
use kangal_kernel::hlr::ViewFrame;

/// The choices, in the order of [`VIEW_SETS`].
pub(super) const SET_KEYS: &[&str] = &[
    "drw_with_none",
    "drw_with_usual",
    "drw_with_usual_iso",
    "drw_with_all",
    "drw_with_all_iso",
];

const USUAL: &[Direction] = &[Direction::Left, Direction::Top];
const ALL: &[Direction] = &Direction::ALL;

/// The projections of each choice, and whether an isometric view is made.
const VIEW_SETS: [(&[Direction], bool); 5] = [
    (&[], false),
    (USUAL, false),
    (USUAL, true),
    (ALL, false),
    (ALL, true),
];

pub(super) fn set_of(choice: usize) -> (&'static [Direction], bool) {
    VIEW_SETS[choice.min(VIEW_SETS.len() - 1)]
}

/// What stands on one side of the front view: millimetres of the model, and
/// of the paper between the views.
#[derive(Clone, Copy, Default)]
struct Side {
    model: f64,
    paper: f64,
}

/// The room `views` take around a front view of a part `size` wide, high
/// and deep: on its left, right, below and above.
fn sides(views: &[Direction], size: DVec3, method: Projection) -> [Side; 4] {
    let mut out = [Side::default(); 4];
    for dir in views {
        let side = dv::projection_side(*dir, method);
        let at = match (side.x < 0.0, side.x > 0.0, side.y < 0.0) {
            (true, ..) => 0,
            (_, true, _) => 1,
            (.., true) => 2,
            _ => 3,
        };
        let deep = if *dir == Direction::Rear {
            size.x
        } else {
            size.z
        };
        out[at].model += deep;
        out[at].paper += if at < 2 { GAP } else { GAP + LABEL_SPACE };
    }
    // The label of the lowest view.
    out[2].paper += LABEL_SPACE;
    out
}

/// The scale for a front view with `views`: the sheet's own where they all
/// fit at it, unless `fill` asks for the largest that does.
pub(super) fn scale(sheet: &DrawingSheet, views: &[Direction], size: DVec3, fill: bool) -> f64 {
    let [left, right, below, above] = sides(views, size, sheet.projection);
    let model = DVec2::new(
        left.model + size.x + right.model,
        below.model + size.y + above.model,
    );
    let paper = DVec2::new(left.paper + right.paper, below.paper + above.paper);
    let room = dv::free_size(sheet);
    if !fill && (model * sheet.scale + paper).cmple(room).all() {
        return sheet.scale;
    }
    dv::largest_scale(model, paper, room)
}

/// The frame of a view that looks as `named` does, through `origin`.
pub(super) fn frame_as(named: &KeptView, origin: DVec3) -> Option<ViewFrame> {
    let [x, y] = named.axes?;
    Some(ViewFrame { origin, x, y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_views_need_room_on_every_side() {
        let size = DVec3::new(100.0, 60.0, 20.0);
        let s = sides(ALL, size, Projection::FirstAngle).map(|s| (s.model, s.paper));
        // The rear view (100) stands beyond the one from the left (20).
        let row = GAP + LABEL_SPACE;
        assert_eq!(
            s,
            [
                (20.0, GAP),
                (120.0, 2.0 * GAP),
                (20.0, row + LABEL_SPACE),
                (20.0, row)
            ]
        );
        let third = sides(USUAL, size, Projection::ThirdAngle).map(|s| s.model);
        assert_eq!(third, [20.0, 0.0, 0.0, 20.0]);
    }
}
