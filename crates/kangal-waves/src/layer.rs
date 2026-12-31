// SPDX-License-Identifier: AGPL-3.0-or-later
//! The layer in which waves that leave die out without coming back. In it
//! the distance from the middle is stretched into the complex numbers,
//! `r → r - j ∫α dr`, which is the same as a material whose permittivity and
//! permeability have a direction and a loss (W. C. Chew, W. H. Weedon,
//! Microw. Opt. Technol. Lett. 7 (1994) 599; for balls and columns F. L.
//! Teixeira, W. C. Chew, IEEE Microw. Guided Wave Lett. 7 (1997) 371). `α`
//! does not follow the frequency, so one matrix serves all of them.

use crate::model::Open;
use crate::vector::{add, C3, J, NOTHING, ONE};
use faer::c64;
use kangal_field::vec3::{dot, norm, V3};

/// `α` at the end of the layer; it starts from 0 and grows with the square
/// of the depth.
const STRONGEST: f64 = 3.0;
/// A place no deeper in than this part of the room is at its rim: rounding
/// must not lay the corners of a mesh made round into the layer.
const AT_RIM: f64 = 1e-9;

/// By what permittivity and permeability are multiplied at a place.
pub(crate) struct Stretched {
    /// Along the way out, along the axis of a column, and across both.
    parts: [c64; 3],
    out: V3,
    axis: V3,
}

impl Open {
    /// `None` where nothing is stretched.
    pub(crate) fn at(&self, p: V3) -> Option<Stretched> {
        let mut d = [0.0; 3];
        let mut axis = [0.0; 3];
        for k in 0..3 {
            match self.free[k] {
                true => d[k] = p[k] - self.centre[k],
                false => axis[k] = 1.0,
            }
        }
        let r = norm(d);
        let depth = r - self.inner;
        if depth <= AT_RIM * self.outer {
            return None;
        }
        let part = depth / (self.outer - self.inner);
        let s = ONE - J * (STRONGEST * part * part);
        let turned = ONE - J * (STRONGEST * part * part * depth / (3.0 * r));
        let parts = match self.free.iter().filter(|f| **f).count() {
            3 => [turned * turned / s, s, s],
            2 => [turned / s, s * turned, s / turned],
            _ => [ONE / s, s, s],
        };
        Some(Stretched {
            parts,
            out: d.map(|v| v / r),
            // Only a column has one.
            axis: if parts[1] == parts[2] { [0.0; 3] } else { axis },
        })
    }
}

impl Stretched {
    fn with(&self, parts: [c64; 3], v: V3) -> C3 {
        let [out, axis, across] = parts;
        let mut sum = [NOTHING; 3];
        add(&mut sum, across, v);
        add(&mut sum, (out - across) * dot(self.out, v), self.out);
        add(&mut sum, (axis - across) * dot(self.axis, v), self.axis);
        sum
    }

    /// The factor of the permittivity times `v`.
    pub fn times(&self, v: V3) -> C3 {
        self.with(self.parts, v)
    }

    /// One over the factor of the permeability, times `v`.
    pub fn over(&self, v: V3) -> C3 {
        self.with(self.parts.map(|p| ONE / p), v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::dot as cdot;

    fn open(free: [bool; 3]) -> Open {
        Open {
            centre: [1.0, 0.0, 0.0],
            inner: 2.0,
            outer: 3.0,
            free,
        }
    }

    #[test]
    fn nothing_changes_before_the_layer() {
        assert!(open([true; 3]).at([2.0, 1.0, 1.0]).is_none());
        assert!(open([true, true, false]).at([2.0, 1.0, 50.0]).is_none());
        // Rounding does not carry a place at the rim into it.
        assert!(open([true; 3]).at([1.0, 0.0, 2.0 + 1e-15]).is_none());
        // It starts softly.
        let s = open([true; 3]).at([1.0, 0.0, 2.001]).unwrap();
        assert!((s.times([0.0, 0.0, 1.0])[2] - ONE).norm() < 1e-4);
    }

    #[test]
    fn times_and_over_undo_each_other() {
        for free in [[true; 3], [true, true, false], [false, true, false]] {
            let s = open(free).at([2.1, 2.7, 0.4]).unwrap();
            for v in [[1.0, 0.0, 0.0], [0.3, -0.2, 0.9]] {
                let w = s.over(v);
                for (k, wanted) in v.iter().enumerate() {
                    let mut row = [0.0; 3];
                    row[k] = 1.0;
                    // The factor is symmetric: its rows are its columns.
                    let back: c64 = (0..3).map(|i| s.times(row)[i] * w[i]).sum();
                    assert!((back - *wanted).norm() < 1e-12);
                }
            }
            // A wave loses: the part across has a negative imaginary part.
            let across = [0.0, 0.0, 1.0];
            assert!(cdot(across, s.times(across)).im < 0.0 || free[2]);
        }
    }
}
