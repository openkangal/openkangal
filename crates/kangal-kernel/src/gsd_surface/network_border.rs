// SPDX-License-Identifier: AGPL-3.0-or-later
//! A net of curves that leaves surfaces along its border in their tangent
//! planes (docs/design/surface-options.md §5).
//!
//! What the direction across a border lacks to lie in the support's tangent
//! plane is added by a term that is flat at the next curve of the net. It is
//! nothing where a curve of the net meets the border, as long as that curve
//! is tangent to the support itself, so the surface still runs through all of
//! them.

use super::fitted::Row;
use super::SurfError;
use crate::surface::Surface;
use glam::DVec3;

/// The step of the differences at the border, as a share of the first span.
const STEP: f64 = 2e-3;

/// The sine of the largest angle between a curve of the net and the support
/// it leaves.
const TANGENT: f64 = 1e-3;

/// The sine of the largest angle left between surface and support once both
/// borders of a corner are bent.
const CORNER: f64 = 1e-2;

/// One border on a support.
pub(super) struct Border<'a> {
    pub faces: &'a [Surface],
    /// The common place of the border and the way to the next curve of the
    /// net, signed.
    pub at: f64,
    pub to_next: f64,
}

/// `t` near 0, flat at 0 but for its slope, nothing from 1 on.
fn fading(t: f64) -> f64 {
    if t >= 1.0 {
        return 0.0;
    }
    let t3 = t * t * t;
    t - 6.0 * t3 + 8.0 * t3 * t - 3.0 * t3 * t * t
}

impl Border<'_> {
    /// The places the direction across is read at.
    pub fn places(&self) -> [f64; 5] {
        [0.0, 1.0, 2.0, 3.0, 4.0].map(|k| self.at + self.to_next * STEP * k)
    }

    /// The share of the term at the common place `x`.
    pub fn share(&self, x: f64) -> f64 {
        let t = (x - self.at) / self.to_next;
        if t < 0.0 {
            t
        } else {
            fading(t)
        }
    }

    /// What the way across lacks at the border, over the first span, from the
    /// points at [`Border::places`]; and the sine of the angle it stands off
    /// the tangent plane by.
    pub fn lack(&self, p: [DVec3; 5]) -> (DVec3, f64) {
        let across =
            (p[0] * -25.0 + p[1] * 48.0 - p[2] * 36.0 + p[3] * 16.0 - p[4] * 3.0) / (12.0 * STEP);
        let normal = (self.faces.iter())
            .map(|s| {
                let (uv, q) = s.closest(p[0]);
                (q.distance(p[0]), s.normal(uv))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(DVec3::ZERO, |x| x.1.normalize_or_zero());
        let off = across.dot(normal);
        (-normal * off, off.abs() / across.length().max(1e-300))
    }

    /// The lacks where the curves of the net cross the border, small as they
    /// are; one that is not is refused with the curve's place in the net.
    pub fn at_curves(
        &self,
        points: impl Iterator<Item = [DVec3; 5]>,
    ) -> Result<Vec<DVec3>, SurfError> {
        points
            .enumerate()
            .map(|(curve, p)| match self.lack(p) {
                (lack, sine) if sine <= TANGENT => Ok(lack),
                (_, sine) => Err(SurfError::NetworkTangent {
                    curve,
                    angle: sine.asin(),
                }),
            })
            .collect()
    }
}

/// The rows of the net at the border's places.
pub(super) fn rows_at<'r>(
    border: &Border,
    row: &dyn Fn(f64) -> Result<Row<'r>, SurfError>,
) -> Result<[Row<'r>; 5], SurfError> {
    let [a, b, c, d, e] = border.places();
    Ok([row(a)?, row(b)?, row(c)?, row(d)?, row(e)?])
}

/// Whether `row` of the finished net, read at the border's places for some
/// places along it, is tangent there.
pub(super) fn settled(border: &Border, rows: &[Row; 5], along: &[f64]) -> Result<(), SurfError> {
    let worst = (along.iter())
        .map(|&u| border.lack([0, 1, 2, 3, 4].map(|k| rows[k](u))).1)
        .fold(0.0, f64::max);
    if worst > CORNER {
        return Err(SurfError::NetworkCorner {
            angle: worst.asin(),
        });
    }
    Ok(())
}
