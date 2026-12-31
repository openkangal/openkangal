// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of a cube in displacements that are even or odd about its
//! middle planes.
//!
//! With `s` for the sum and `d` for the difference of the two ends along
//! each axis, the 24 displacements become 24 patterns. A material that is
//! symmetric about the three planes couples a pattern to two others at most,
//! so the product takes 72 multiplications instead of 576, and the patterns
//! of a whole row of cubes are made at once.

use super::real::Real;
use super::stiffness::{high, Matrix24};

/// The stiffness as the couplings that are not zero.
#[derive(Clone, Debug)]
pub(crate) struct Parity<T> {
    /// `(row, column, value)`; pattern `p` of direction `c` is `3 p + c`,
    /// where the bits x, y, z of `p` tell the axes along which it is odd.
    pub terms: Vec<(usize, usize, T)>,
}

impl<T: Real> Parity<T> {
    pub fn of(k: &Matrix24) -> Parity<T> {
        // Displacements from patterns: u_a = Σ ± q_p / 8, so that q are the
        // plain sums and differences.
        let sign = |a: usize, p: usize| {
            let odd = (0..3).filter(|&x| high(p, x) && !high(a, x)).count();
            if odd % 2 == 0 {
                0.125
            } else {
                -0.125
            }
        };
        let largest = k.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
        let mut terms = Vec::new();
        for row in 0..24 {
            for column in 0..24 {
                let mut v = 0.0;
                for a in 0..8 {
                    for b in 0..8 {
                        let own = k[3 * a + row % 3][3 * b + column % 3];
                        v += sign(a, row / 3) * own * sign(b, column / 3);
                    }
                }
                if v.abs() > 1e-13 * largest {
                    terms.push((row, column, T::of(v)));
                }
            }
        }
        Parity { terms }
    }
}
