// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat triangle of the skin. Design: `docs/design/sound.md`, "Into the
//! open".

use kangal_field::vec3::{cross, dot, norm, sub, V3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// Anticlockwise seen from the fluid.
    pub corners: [V3; 3],
    pub centre: V3,
    /// Into the fluid, of length one.
    pub normal: V3,
    pub area: f64,
    /// The longest edge.
    pub size: f64,
}

impl Piece {
    /// `None` for a triangle without an area.
    pub fn of(corners: [V3; 3]) -> Option<Piece> {
        let [a, b, c] = corners;
        let twice = cross(sub(b, a), sub(c, a));
        let length = norm(twice);
        let size = [sub(b, a), sub(c, b), sub(a, c)]
            .map(norm)
            .into_iter()
            .fold(0.0, f64::max);
        if !(length > 1e-12 * size * size && length.is_finite()) {
            return None;
        }
        Some(Piece {
            corners,
            centre: [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0),
            normal: twice.map(|v| v / length),
            area: 0.5 * length,
            size,
        })
    }

    /// Three points, each for a third of the area, exact to the second
    /// degree.
    pub(crate) fn points(&self) -> [V3; 3] {
        let c = &self.corners;
        [0, 1, 2].map(|i| {
            let (j, l) = ((i + 1) % 3, (i + 2) % 3);
            [0, 1, 2].map(|k| (4.0 * c[i][k] + c[j][k] + c[l][k]) / 6.0)
        })
    }
}

/// A plane, by a point on it and its normal of length one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mirror {
    pub point: V3,
    pub normal: V3,
}

impl Mirror {
    /// How far `p` is before the plane.
    pub fn before(&self, p: V3) -> f64 {
        dot(sub(p, self.point), self.normal)
    }

    pub fn image(&self, p: V3) -> V3 {
        let twice = 2.0 * self.before(p);
        [0, 1, 2].map(|k| p[k] - twice * self.normal[k])
    }

    pub fn turned(&self, d: V3) -> V3 {
        let twice = 2.0 * dot(d, self.normal);
        [0, 1, 2].map(|k| d[k] - twice * self.normal[k])
    }
}
