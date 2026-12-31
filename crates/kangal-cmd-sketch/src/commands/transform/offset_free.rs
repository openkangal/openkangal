// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sketcher Offset of a spline or ellipse: which side the cursor is on
//! and the fitted copy of a closed one (docs/design/spline.md, "Offset").

use super::Offset;
use crate::curve_offset::{turning_area, FreeCurve};
use crate::sketch::{ElementId, OffsetJoint, SketchEntity};
use glam::DVec2;

/// Is `cursor` on the left of the travel along `curve` (`reversed`: from its
/// end)? For a closed curve: outside it, as for a circle.
pub(super) fn left_of(curve: &SketchEntity, reversed: bool, cursor: DVec2) -> bool {
    let Some(free) = FreeCurve::of(curve) else {
        return true;
    };
    let t = free.project(cursor);
    let left = free.tangent(t).perp_dot(cursor - free.point(t)) >= 0.0;
    if free.closed {
        left != (turning_area(&free) > 0.0)
    } else {
        left != reversed
    }
}

/// The offset of a closed spline or whole ellipse to one side.
pub(super) fn closed(
    ids: &[ElementId],
    curve: &SketchEntity,
    distance: f64,
    outside: bool,
) -> Result<Offset, &'static str> {
    let free = FreeCurve::of(curve).ok_or("err_offset_chain")?;
    // Outside a counter-clockwise curve is its right.
    let d = if outside == (turning_area(&free) > 0.0) {
        -distance
    } else {
        distance
    };
    Ok(Offset {
        ids: ids.to_vec(),
        reversed: vec![false],
        joints: vec![OffsetJoint::Open],
        round: Vec::new(),
        sides: vec![if d > 0.0 { 1 } else { -1 }],
        curves: vec![free.offset(d, 0.0, 0.0)?],
        distance,
    })
}
