// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shapes of the walls that keep their support whole: the turn of a
//! tear drop (docs/design/sheetmetal-flanges.md). The bend and wall
//! themselves are [`super::wall_on_edge`]'s with `keep_support`.

use super::SheetError;
use crate::tol::LINEAR;
use std::f64::consts::PI;

/// Whether a border rolled by `turn` (more than 180 degrees) with a straight
/// part of `length` behind it stays clear of the sheet it rolls over: the lower
/// corner of its end stands `r - R` below the axis' height at every fibre `r`.
pub fn roll_clears(radius: f64, thickness: f64, turn: f64, length: f64) -> bool {
    [radius, radius + thickness]
        .iter()
        .all(|r| radius - r * turn.cos() + length * turn.sin() >= -LINEAR)
}

/// The gap a tear drop's end leaves above the sheet it comes down to, so
/// the solid stays one piece without touching itself: 0.1 mm, at most half
/// the radius.
pub fn tear_drop_gap(radius: f64) -> f64 {
    (radius / 2.0).min(0.1)
}

/// The turn of a tear drop of inner radius `radius` whose straight part is
/// `length` long: past 180 degrees until the end of the straight part comes
/// down to [`tear_drop_gap`] above the sheet. With `theta` the turn, the
/// end stands `R(1 - cos theta) + L sin theta` above it.
pub fn tear_drop_turn(radius: f64, length: f64) -> Result<f64, SheetError> {
    if !(radius.is_finite() && radius > LINEAR) {
        return Err(SheetError::BadValue(
            "the bend radius must be greater than 0",
        ));
    }
    if !(length.is_finite() && length > radius + LINEAR) {
        return Err(SheetError::BadValue(
            "a tear drop's length must exceed its bend radius",
        ));
    }
    let gap = tear_drop_gap(radius);
    let height = |theta: f64| radius * (1.0 - theta.cos()) + length * theta.sin() - gap;
    let (mut lo, mut hi) = (PI, PI + 2.0 * (radius / length).atan());
    for _ in 0..100 {
        let mid = (lo + hi) / 2.0;
        if height(mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(lo)
}
