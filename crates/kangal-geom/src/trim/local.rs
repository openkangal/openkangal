// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tolerance of a free-form face where it bends gently.
//!
//! [`chord_tolerance`] follows the tightest radius of the whole face. A wing
//! with a leading edge of 2 mm radius would have its nearly flat sides cut
//! to the few micrometres that edge needs. A gap above that tolerance is
//! therefore let through where the surface turns little between the points
//! compared: that place is then as smooth as a cylinder of its own radius
//! with the same number of segments per turn.

use super::*;

/// The largest gap let through, as a part of the face's size across.
const CAP: f64 = 5e-4;

pub(super) struct LocalTolerance {
    /// The least cosine between the normals at the ends and in the middle.
    turn: f64,
    cap: f64,
    tol: f64,
}

impl LocalTolerance {
    /// `None` for the analytic surfaces: they have one radius for the whole
    /// face. `pts` are the points of its boundary, `step` is the angle of a
    /// segment, `tol` the tolerance of the tightest place.
    pub(super) fn new(surface: &Surface, pts: &[DVec3], step: f64, tol: f64) -> Option<Self> {
        let Surface::Bspline(_) = surface else {
            return None;
        };
        let first = *pts.first()?;
        let (lo, hi) = pts
            .iter()
            .fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
        let mut ext = (hi - lo).to_array();
        ext.sort_by(f64::total_cmp);
        let cap = CAP * ext[1];
        // The tolerance of a cylinder passes an edge over 1.4 segments, so
        // 0.7 of one from its middle to an end.
        (cap > tol).then(|| LocalTolerance {
            turn: (0.75 * step).cos(),
            cap,
            tol,
        })
    }

    /// The gap to judge: the tolerance itself (just passed) where `gap` is
    /// let through, `gap` otherwise. `at` is the normal where the gap was
    /// measured, `ends` the normals at the corners.
    pub(super) fn judge(&self, gap: f64, at: DVec3, ends: impl Iterator<Item = DVec3>) -> f64 {
        let mut ends = ends;
        if gap <= self.cap && ends.all(|n| n.dot(at) >= self.turn) {
            self.tol
        } else {
            gap
        }
    }
}
