// SPDX-License-Identifier: AGPL-3.0-or-later
//! How high a solid stands over the places of the skin it is filled from.

use crate::error::LayupError;
use crate::skin::{Skin, Spot};
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::solid_distance::SolidDistance;

/// A place is asked this far to both sides of itself, mm: a ray that runs into
/// an edge between two faces says nothing for sure.
const ASIDE: f64 = 1e-4;

/// Heights that differ by more, mm, stand on two sides of a wall.
const STEP: f64 = 0.01;

/// What the ray along the normal meets over a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Reach {
    /// From the skin to where the solid ends first; 0 where it does not begin
    /// on the skin.
    pub height: f64,
    /// Material that begins again above a hollow, mm along the ray.
    pub beyond: f64,
}

pub(super) struct Heights<'a> {
    pub solid: &'a SolidDistance,
    pub skin: &'a Skin,
}

/// The stretches inside, from crossings in their order.
fn reach(ways: &[(f64, FaceId, bool)]) -> Reach {
    let mut out = Reach::default();
    let (mut inside, mut from, mut ended) = (true, 0.0, false);
    for &(t, _, leaves) in ways {
        // The second of two faces that meet in this place.
        if leaves != inside {
            // Into the solid before out of it: it does not begin on the skin.
            if !leaves && !ended {
                return Reach::default();
            }
            continue;
        }
        match (leaves, ended) {
            (true, false) => (out.height, ended) = (t, true),
            (true, true) => out.beyond += t - from,
            (false, _) => from = t,
        }
        inside = !inside;
    }
    out
}

impl Heights<'_> {
    /// One ray, for a place that is not on an edge of the solid.
    pub fn plain(&self, spot: &Spot) -> Option<Reach> {
        let ways = self.solid.crossings(spot.point, spot.normal).ok()?;
        Some(reach(&ways))
    }

    /// Asked twice, beside the place; at a wall the lower side counts.
    pub fn sure(&self, spot: &Spot) -> Result<Reach, LayupError> {
        let x = spot.normal.any_orthonormal_vector();
        // Along no edge that runs with the axes.
        let aside = ASIDE * (0.8 * x + 0.6 * spot.normal.cross(x));
        let ask = |by: DVec3| self.plain(&self.skin.at(spot.point + by, Some(spot.face)));
        let (a, b) = (ask(aside), ask(-aside));
        match (a, b) {
            (Some(a), Some(b)) if (a.height - b.height).abs() <= STEP => Ok(Reach {
                height: 0.5 * (a.height + b.height),
                beyond: 0.5 * (a.beyond + b.beyond),
            }),
            (Some(a), Some(b)) if a.height < b.height => Ok(a),
            (Some(_), Some(b)) => Ok(b),
            (Some(one), None) | (None, Some(one)) => Ok(one),
            (None, None) => (self.plain(spot)).ok_or_else(|| {
                let p = spot.point;
                LayupError::Body(format!(
                    "the height of the solid over ({:.2}, {:.2}, {:.2}) cannot be read",
                    p.x, p.y, p.z
                ))
            }),
        }
    }

    /// The faces of the solid at both ends of the stretch over a place.
    pub fn ends(&self, spot: &Spot) -> Option<[FaceId; 2]> {
        let up = self.solid.crossings(spot.point, spot.normal).ok()?;
        let far = up.first().filter(|w| w.2)?;
        let middle = spot.point + spot.normal * (0.5 * far.0);
        let down = self.solid.crossings(middle, -spot.normal).ok()?;
        Some([down.first()?.1, far.1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_from_crossings() {
        let is = |ways: &[(f64, bool)]| {
            let ways: Vec<_> = ways.iter().map(|w| (w.0, 0, w.1)).collect();
            let r = reach(&ways);
            [r.height, r.beyond]
        };
        assert_eq!(is(&[]), [0.0, 0.0]);
        assert_eq!(is(&[(4.0, true)]), [4.0, 0.0]);
        // Through the edge between two faces.
        assert_eq!(is(&[(4.0, true), (4.0, true)]), [4.0, 0.0]);
        // Above a hollow there is 3 more.
        let hollow = [(4.0, true), (6.0, false), (9.0, true)];
        assert_eq!(is(&hollow), [4.0, 3.0]);
        // The solid begins above the skin.
        assert_eq!(is(&[(1.0, false), (5.0, true)]), [0.0, 0.0]);
    }
}
