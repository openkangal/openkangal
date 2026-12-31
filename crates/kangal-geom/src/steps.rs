// SPDX-License-Identifier: AGPL-3.0-or-later
//! How finely a face is cut into triangles (docs/design/view-display.md §7,
//! "Smooth by itself").
//!
//! The mesh of the update takes one number of segments a turn for the whole
//! body. The mesh drawn follows a distance instead: every direction of every
//! face has the steps that distance needs, so a large ring with small
//! fillets has many steps round the ring and few across the fillets.

/// The segments a full turn has along the two directions of a face, and the
/// distance its triangles keep to the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    /// Round the axis (`u`).
    pub u: usize,
    /// Across it: the small circle of a torus, the meridian of a sphere.
    pub v: usize,
    /// The distance (mm) asked for; `None` leaves it to the segments.
    pub sag: Option<f64>,
}

/// The fewest segments a turn the tilt of triangles is judged by when a
/// distance is asked for: a finer distance needs no straighter triangles,
/// their normals are smooth anyway.
const TILT: usize = 48;

impl Steps {
    /// `segments` in both directions.
    pub fn even(segments: usize) -> Steps {
        Steps {
            u: segments,
            v: segments,
            sag: None,
        }
    }

    /// The segments the tilt between neighbours is judged by.
    pub(crate) fn turn(&self) -> usize {
        let fewest = self.u.min(self.v).max(1);
        match self.sag {
            Some(_) => fewest.min(TILT),
            None => fewest,
        }
    }

    /// What tells these steps from others.
    pub(crate) fn digest(&self) -> (usize, usize, u64) {
        (self.u, self.v, self.sag.map_or(0, f64::to_bits))
    }
}

impl From<usize> for Steps {
    fn from(segments: usize) -> Steps {
        Steps::even(segments)
    }
}
