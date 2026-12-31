// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether a result holds the material it should: for bodies with edges that
//! have a gap (docs/design/booleans.md, "Edges with a gap") and for bodies
//! whose faces nearly lie on each other ("Faces that nearly coincide").
//!
//! [`crate::check::check_solid`] says whether a result is a solid, not
//! whether it is the right one. Where faces do not meet exactly a ray or a
//! curve may slip between them, so the result is compared with its inputs
//! again, by points: on both sides of every one of its faces, and spread over
//! the bodies. One point that contradicts, or too few that say anything, and
//! the result is not given out.

use super::chart::FaceChart;
use super::classify::point_in;
use super::imprint::Input;
use super::{BooleanError, Operand};
use crate::brep::Solid;
use crate::intersect::Aabb;
use glam::DVec3;

/// Points spread over each box.
const SPREAD: usize = 24;
/// Smallest distance from a face at which its two sides are asked, mm.
const BESIDE: f64 = 1e-3;

/// Whether a body has edges with a gap.
pub(super) fn is_open(s: &Solid) -> bool {
    s.edges.iter().any(|e| e.gap > 0.0)
}

/// A body made ready to be asked about points.
pub(super) struct Judge<'a>(Input<'a>);

/// Whether `p` is inside `body`, `None` when no ray says so for sure.
pub(super) fn inside(body: &Input, p: DVec3) -> Option<bool> {
    let charts: Vec<&FaceChart> = body.charts.iter().map(|c| &**c).collect();
    point_in(&charts, &body.boxes, &body.bbox, p)
}

impl<'a> Judge<'a> {
    pub fn new(s: &'a Solid) -> Result<Judge<'a>, BooleanError> {
        Input::new(Operand::A, s).map(Judge)
    }

    /// Whether `p` is inside the body, `None` when no ray says so for sure.
    pub fn inside(&self, p: DVec3) -> Option<bool> {
        inside(&self.0, p)
    }

    pub fn bounds(&self) -> Aabb {
        self.0.bbox
    }
}

/// Point `k` of a sequence that fills `bx` evenly.
fn spread(bx: &Aabb, k: usize) -> DVec3 {
    let part = |base: usize| {
        let (mut k, mut f, mut x) = (k + 1, 1.0, 0.0);
        while k > 0 {
            f /= base as f64;
            x += f * (k % base) as f64;
            k /= base;
        }
        x
    };
    bx.min + (bx.max - bx.min) * DVec3::new(part(2), part(3), part(5))
}

/// Compares `result` (`None`: nothing is left) with `truth`, whether a point
/// is to be inside it as far as that is known; `boxes` is where to look.
pub(super) fn checked(
    result: Option<&Solid>,
    boxes: &[Aabb],
    truth: impl Fn(DVec3) -> Option<bool> + Sync,
) -> Result<(), BooleanError> {
    let refused = |what| Err(BooleanError::Assembly { what });
    let judge = result.map(Judge::new).transpose()?;
    // Both sides of every face.
    if let (Some(s), Some(judge)) = (result, &judge) {
        let h = (4.0 * s.accuracy()).max(BESIDE);
        let sides = crate::parallel::map(s.faces.len(), |f| {
            let chart = &judge.0.charts[f];
            let uv = *chart.interior().first()?;
            let (p, n) = (chart.surface.eval(uv), s.faces[f].normal(uv));
            let said = [truth(p - n * h), truth(p + n * h)];
            let right = said[0] != Some(false) && said[1] != Some(true);
            said.iter().any(Option::is_some).then_some(right)
        });
        if crate::interrupt::stopped() {
            return Err(BooleanError::Stopped);
        }
        if sides.contains(&Some(false)) {
            return refused("a face of the result is not where the bodies end");
        }
        if 2 * sides.iter().flatten().count() < sides.len() {
            return refused("the result could not be compared with the bodies");
        }
    }
    spread_over(judge.as_ref(), boxes, truth)
}

/// Compares the body of `judge` (`None`: nothing is left) with `truth` at
/// points spread over `boxes`.
pub(super) fn spread_over(
    judge: Option<&Judge>,
    boxes: &[Aabb],
    truth: impl Fn(DVec3) -> Option<bool> + Sync,
) -> Result<(), BooleanError> {
    let same = crate::parallel::map(SPREAD * boxes.len(), |k| {
        let p = spread(&boxes[k / SPREAD], k % SPREAD);
        let have = match judge {
            Some(j) => j.inside(p)?,
            None => false,
        };
        Some(have == truth(p)?)
    });
    if crate::interrupt::stopped() {
        return Err(BooleanError::Stopped);
    }
    if same.contains(&Some(false)) {
        return Err(BooleanError::Assembly {
            what: "the result does not hold the material of the bodies",
        });
    }
    Ok(())
}
