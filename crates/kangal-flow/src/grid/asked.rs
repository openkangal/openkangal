// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells halved until they are as small as is asked for in a place or at a face.

use crate::region::{Fineness, Walls};
use glam::DVec3;

/// A cell as long as is asked for, to a rounding, is not halved.
const AS_LONG: f64 = 1.001;

/// How often cells of `size` are halved at most to be as small as is asked for anywhere.
pub(super) fn deepest(fine: &Fineness, size: f64) -> u32 {
    let asked = (fine.within.iter().map(|f| f.size)).chain(fine.on_faces.values().copied());
    let least = asked.fold(fine.marks.least(), f64::min);
    let often = (size / (AS_LONG * least)).log2().ceil();
    // No size asked for is none, and neither is one that is no number.
    if often > 0.0 {
        often.min(f64::from(u32::MAX)) as u32
    } else {
        0
    }
}

/// Is a cell from `low` to `high` larger than what is asked for where it is? `size`: of its
/// longest side that can be halved.
pub(super) fn is_too_large(
    (low, high): (DVec3, DVec3),
    size: f64,
    walls: &dyn Walls,
    fine: &Fineness,
) -> bool {
    let above = |most: f64| size > AS_LONG * most;
    if (fine.within.iter()).any(|f| above(f.size) && f.place.meets(low, high)) {
        return true;
    }
    if fine.marks.below((low, high), size / AS_LONG) {
        return true;
    }
    if !fine.on_faces.values().any(|most| above(*most)) {
        return false;
    }
    let half = 0.5 * low.distance(high);
    let asks = |p: DVec3, reach: f64| {
        let n = walls.nearest(p);
        let own = fine.on_faces.get(&n.face);
        n.distance.abs() < reach && own.is_some_and(|most| above(*most))
    };
    // One more row of small cells, as at every wall. In a corner another face may be nearer
    // to the middle, but not to all corners of the cell.
    let middle = 0.5 * (low + high);
    asks(middle, half + size)
        || walls.nearest(middle).distance.abs() < half + size
            && (0..8).any(|c| {
                let side = |k: usize| if c >> k & 1 == 0 { low[k] } else { high[k] };
                asks(DVec3::new(side(0), side(1), side(2)), size)
            })
}
