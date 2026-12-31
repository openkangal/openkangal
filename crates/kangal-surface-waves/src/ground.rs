// SPDX-License-Identifier: AGPL-3.0-or-later
//! An endless plane of metal: behind it stands an image of everything, whose
//! currents along the plane are turned round and across it kept.

use crate::skin::Triangle;
use crate::{Element, SkinError};
use kangal_field::vec3::{dot, norm, V3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// A point on it.
    pub point: V3,
    /// Towards the bodies, of length one.
    pub normal: V3,
}

impl Ground {
    pub fn of(point: V3, normal: V3) -> Result<Ground, SkinError> {
        let length = norm(normal);
        if !(length > 0.0 && length.is_finite()) {
            return Err(SkinError::BadValue("the direction of the ground".into()));
        }
        let normal = normal.map(|v| v / length);
        Ok(Ground { point, normal })
    }

    /// How far `p` is above it.
    pub fn above(&self, p: V3) -> f64 {
        dot([0, 1, 2].map(|k| p[k] - self.point[k]), self.normal)
    }

    fn behind(&self, p: V3) -> V3 {
        let twice = 2.0 * self.above(p);
        [0, 1, 2].map(|k| p[k] - twice * self.normal[k])
    }

    /// The image of a triangle with its unknowns; `None`: it has no area.
    pub(crate) fn triangle(&self, t: &Triangle) -> Option<Triangle> {
        let mut out = Triangle::of(t.corners.map(|c| self.behind(c)))?;
        // A mirrored current turned round.
        out.sides = t.sides.map(|s| {
            s.map(|mut s| {
                s.times = -s.times;
                s
            })
        });
        Some(out)
    }

    pub(crate) fn element(&self, e: &Element) -> Element {
        let across = (0..3).fold(faer::c64::default(), |sum, k| {
            sum + e.moment[k] * self.normal[k]
        });
        Element {
            at: self.behind(e.at),
            moment: [0, 1, 2].map(|k| across * (2.0 * self.normal[k]) - e.moment[k]),
        }
    }
}
