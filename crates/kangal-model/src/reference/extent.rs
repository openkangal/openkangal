// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size reference planes are drawn at.

use crate::command::ModelCx;
use glam::DVec3;

/// The centre of the part's solids and half the size a plane patch is
/// drawn at ("sized to the part"): 50 mm without solids.
pub fn part_extent(cx: &dyn ModelCx) -> (DVec3, f64) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for shape in &cx.build().shapes {
        // Not the other components of a part edited in context.
        if crate::product::is_context_item(shape.feature) {
            continue;
        }
        if let Some((a, b)) = shape.mesh.bounds() {
            lo = lo.min(a);
            hi = hi.max(b);
        }
    }
    if lo.x.is_finite() {
        ((lo + hi) / 2.0, ((hi - lo).length() * 0.4).max(10.0))
    } else {
        (DVec3::ZERO, 50.0)
    }
}
