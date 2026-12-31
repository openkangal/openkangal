// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sides of triangles that bow with the turns at their ends, when those turns are
//! no longer tiny (docs/design/shells-and-beams.md, "Bent far").
//!
//! For small motions a side bows by the difference of the turns about the normal at
//! its ends. Neighbours that lean against each other do not have the same normal, so
//! each would see another bow of the side they share, and a pull through it would
//! push them over. So the bow is taken from what both share: how far the direction
//! across the side, carried along by the turn of an end, points along the side. That
//! is the turn about the normal less half the product of the turns about the side and
//! about the direction across it.

use super::wall::dot;
use crate::element::{Element, Row, Strains, UNKNOWNS};
use glam::{DMat3, DVec3};

/// A side that bows.
#[derive(Clone, Debug)]
pub(super) struct Bow {
    ends: [usize; 2],
    along: DVec3,
    across: DVec3,
    /// The even strain `e11, e22, g12` it brings for each radian that its second end
    /// turns further than the first.
    strain: [f64; 3],
}

/// The sides of a triangle with how far the turns lead them; none for four corners.
pub(super) fn bows(x: &[DVec3], element: &Element, leads: [f64; 3]) -> Vec<Bow> {
    if x.len() != 3 {
        return Vec::new();
    }
    let [t1, t2, n] = element.stations[0].frame;
    let area = 0.5 * (x[1] - x[0]).cross(x[2] - x[0]).length();
    let bow = |a: usize| {
        let ends = [a, (a + 1) % 3];
        let side = x[ends[1]] - x[a];
        let (dx, dy) = (side.dot(t1), side.dot(t2));
        // As in `tri.rs`, `in_surface`.
        let by = leads[a] / (12.0 * area);
        let along = side.normalize();
        Bow {
            ends,
            along,
            across: n.cross(along),
            strain: [dy * dy, dx * dx, -2.0 * dx * dy].map(|v| by * v),
        }
    };
    (0..3).filter(|a| leads[*a] != 0.0).map(bow).collect()
}

impl Bow {
    /// Both ends with the sign each counts with.
    fn signed(&self) -> [(usize, f64); 2] {
        [(self.ends[0], 0.5), (self.ends[1], -0.5)]
    }

    /// What the turns `d` seen from the frame bring beyond those of small motions.
    fn more(&self, d: &[f64]) -> f64 {
        let own = |(a, by): (usize, f64)| {
            let t = DVec3::from_slice(&d[6 * a + 3..]);
            by * t.dot(self.along) * t.dot(self.across)
        };
        self.signed().map(own).iter().sum()
    }

    /// How that grows with the unknowns.
    fn grows(&self, d: &[f64]) -> Row {
        let mut out = [0.0; UNKNOWNS];
        for (a, by) in self.signed() {
            let t = DVec3::from_slice(&d[6 * a + 3..]);
            let own = self.along * t.dot(self.across) + self.across * t.dot(self.along);
            out[6 * a + 3..6 * a + 6].copy_from_slice(&(own * by).to_array());
        }
        out
    }

    /// Adds the change of [`Bow::grows`] with the unknowns, for the forces in the
    /// surface summed over the element.
    pub fn turned(&self, pull: [f64; 3], n: usize, out: &mut [f64]) {
        let by = dot(&self.strain, &pull);
        let (a, b) = (self.along, self.across);
        let both = DMat3::from_cols(a * b.x, a * b.y, a * b.z);
        let both = (both + both.transpose()) * by;
        for (at, sign) in self.signed() {
            super::carried::add(out, n, [6 * at + 3; 2], &(both * sign));
        }
    }
}

/// The strains in the surface beyond those of small motions.
pub(super) fn more(bows: &[Bow], d: &[f64]) -> [f64; 3] {
    let mut out = [0.0; 3];
    for bow in bows {
        let by = bow.more(d);
        (out.iter_mut().zip(bow.strain)).for_each(|(o, s)| *o += by * s);
    }
    out
}

/// Rows of strains with what the bows add to their growth.
pub(super) fn with_bows(strains: &Strains, bows: &[Bow], d: &[f64]) -> Strains {
    let mut out = *strains;
    for bow in bows {
        let grows = bow.grows(d);
        for (row, s) in out.iter_mut().zip(bow.strain) {
            row.iter_mut().zip(grows).for_each(|(r, g)| *r += s * g);
        }
    }
    out
}
