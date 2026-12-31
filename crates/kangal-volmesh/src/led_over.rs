// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skin edges whose ends no longer lie on what the edge stands for. Where a
//! detail was drawn together ([`crate::leave_out`]) a corner of the skin lies
//! beside the curve and the faces it now belongs to, by up to the width of the
//! detail. A piece from such a corner that is split on the exact curve never gets
//! shorter than that distance: the new point jumps back to the curve, and the
//! mesh is split there for ever. So the skin is led over from the corner to the
//! curve or the surface: a new point keeps its share of the distance.
//!
//! Design: `docs/design/mesh-joined-faces.md`, "Beside a joined place".

use crate::mesher::Mesher;
use crate::skin::Seg;
use glam::DVec3;

/// On a face the skin is back on the surface after this many times the distance
/// of the corner from it.
const BACK_AFTER: f64 = 4.0;
/// A distance below this part of the edge is none.
const NONE: f64 = 1e-9;

impl Mesher<'_> {
    /// The place of segment `seg` at parameter `t`, between those of its ends.
    pub(crate) fn along_segment(&self, seg: &Seg, t: f64) -> DVec3 {
        let edge = &self.solid.edges[seg.edge as usize];
        let exact = edge.eval(t);
        if !self.drawn || !exact.is_finite() {
            return exact;
        }
        let ends = seg.v.map(|v| self.pt(v));
        let off = [0, 1].map(|i| ends[i] - edge.eval(seg.t[i]));
        let share = (t - seg.t[0]) / (seg.t[1] - seg.t[0]);
        match share.is_finite() {
            true => led_over(exact, off, share, ends[0].distance(ends[1])),
            false => exact,
        }
    }

    /// The middle of skin edge `(a, b)` on face `f`, where it is to be split;
    /// `guard` as in [`Mesher::project_face`].
    pub(crate) fn middle_on_face(&self, f: u32, [a, b]: [u32; 2], guard: f64) -> DVec3 {
        let ends = [self.pt(a), self.pt(b)];
        let exact = self.project_middle(f, ends, guard);
        let off = self.off_face(f, [a, b]);
        let far = off[0].length().max(off[1].length());
        if far <= 0.0 {
            return exact;
        }
        let long = ends[0].distance(ends[1]);
        let left = (1.0 - 0.5 * long / (BACK_AFTER * far)).max(0.0);
        led_over(exact, off.map(|o| o * left), 0.5, long)
    }

    /// How far vertices `ends` lie beside face `f`, because of what was drawn
    /// together.
    pub(crate) fn off_face(&self, f: u32, ends: [u32; 2]) -> [DVec3; 2] {
        if !self.drawn {
            return [DVec3::ZERO; 2];
        }
        let surface = &self.solid.faces[f as usize].surface;
        ends.map(|v| {
            let p = self.pt(v);
            let on = surface.eval(self.feet.of(f, surface, p));
            match on.is_finite() {
                true => p - on,
                false => DVec3::ZERO,
            }
        })
    }
}

/// `exact` moved by the `share` of the distances of both ends.
fn led_over(exact: DVec3, off: [DVec3; 2], share: f64, long: f64) -> DVec3 {
    let by = off[0] * (1.0 - share) + off[1] * share;
    match by.length() > NONE * long {
        true => exact + by,
        false => exact,
    }
}

#[cfg(test)]
#[path = "led_over_tests.rs"]
mod tests;
