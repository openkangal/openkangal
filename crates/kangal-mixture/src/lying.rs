// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres that lie many ways: the mean over their directions of the stuff they
//! make when all lie one way (Advani and Tucker 1987). The table of
//! directions is the mean of `d d`; the mean of four `d`, which is seldom
//! known, is taken from it by the hybrid closure.

use crate::stuff::Stuff;
use crate::tensor::{inverse, matrix, times, whole, Matrix3, Matrix6, FACTOR, PAIRS};

/// The table of directions at a place, symmetric with the sum 1 on its
/// diagonal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lying {
    pub table: Matrix3,
}

/// The sum of the diagonal may be off by this much.
const OFF: f64 = 1e-6;

fn same(i: usize, j: usize) -> f64 {
    if i == j {
        1.0
    } else {
        0.0
    }
}

impl Lying {
    /// All along axis 1.
    pub const ONE_WAY: Lying = Lying::along([1.0, 0.0, 0.0]);
    pub const EVERY_WAY: Lying = Lying::along([1.0 / 3.0; 3]);

    /// The parts that lie along 1, 2 and 3, which make 1.
    pub const fn along([a, b, c]: [f64; 3]) -> Lying {
        Lying {
            table: [[a, 0.0, 0.0], [0.0, b, 0.0], [0.0, 0.0, c]],
        }
    }

    /// Can fibres lie so? No direction has less than nothing.
    pub fn is_possible(&self) -> bool {
        let a = &self.table;
        let sum = a[0][0] + a[1][1] + a[2][2];
        let is_even = (0..3).all(|i| (0..3).all(|j| (a[i][j] - a[j][i]).abs() <= OFF));
        let minor = |i: usize, j: usize| a[i][i] * a[j][j] - a[i][j] * a[j][i];
        let minors = [(0, 1), (0, 2), (1, 2)].map(|(i, j)| minor(i, j));
        (sum - 1.0).abs() <= OFF
            && is_even
            && (0..3).all(|i| a[i][i] >= -OFF)
            && minors.iter().all(|m| *m >= -OFF)
            && self.volume() >= -OFF
    }

    fn volume(&self) -> f64 {
        let a = &self.table;
        a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
    }

    /// The mean of four directions by the hybrid closure: exact when all lie
    /// one way and when they lie every way.
    fn four(&self, i: usize, j: usize, k: usize, l: usize) -> f64 {
        let (a, d) = (&self.table, same);
        let plain = d(i, j) * d(k, l) + d(i, k) * d(j, l) + d(i, l) * d(j, k);
        let mixed = a[i][j] * d(k, l)
            + a[i][k] * d(j, l)
            + a[i][l] * d(j, k)
            + a[k][l] * d(i, j)
            + a[j][l] * d(i, k)
            + a[j][k] * d(i, l);
        let f = 1.0 - 27.0 * self.volume();
        (1.0 - f) * (mixed / 7.0 - plain / 35.0) + f * a[i][j] * a[k][l]
    }

    /// The stiffness of `c`, which is even round axis 1, over all directions.
    fn stiffness(&self, c: &Matrix6) -> Matrix6 {
        let c = whole(c);
        let (c11, c22) = (c[0][0][0][0], c[1][1][1][1]);
        let (c12, c23, c66) = (c[0][0][1][1], c[1][1][2][2], c[0][1][0][1]);
        let b1 = c11 + c22 - 2.0 * c12 - 4.0 * c66;
        let b2 = c12 - c23;
        let b3 = c66 + 0.5 * (c23 - c22);
        let b5 = 0.5 * (c22 - c23);
        let (a, d) = (&self.table, same);
        matrix(|i, j, k, l| {
            b1 * self.four(i, j, k, l)
                + b2 * (a[i][j] * d(k, l) + a[k][l] * d(i, j))
                + b3 * (a[i][k] * d(j, l)
                    + a[i][l] * d(j, k)
                    + a[j][l] * d(i, k)
                    + a[j][k] * d(i, l))
                + c23 * d(i, j) * d(k, l)
                + b5 * (d(i, k) * d(j, l) + d(i, l) * d(j, k))
        })
    }

    /// `v1` along a fibre and `v2` across it, over all directions.
    fn two(&self, [v1, v2]: [f64; 2]) -> [f64; 6] {
        let mut out = [0.0; 6];
        for ((o, (i, j)), by) in out.iter_mut().zip(PAIRS).zip(FACTOR) {
            *o = by * ((v1 - v2) * self.table[i][j] + v2 * same(i, j));
        }
        out
    }

    /// The mean of `own`, whose fibres all lie along axis 1. None: the table
    /// is none that fibres can have.
    pub fn mean(&self, own: &Stuff) -> Option<Stuff> {
        if !self.is_possible() {
            return None;
        }
        let stiffness = self.stiffness(&own.stiffness);
        let soft = inverse(&stiffness)?;
        let growth = own.held().map(|b| times(&soft, &self.two([b[0], b[1]])));
        let conductivity = own.conductivity.map(|k| {
            let all = self.two([k[0], k[1]]);
            [all[0], all[1], all[2]]
        });
        Some(Stuff {
            stiffness,
            growth,
            conductivity,
            density: own.density,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inclusion::tests::{mixed, near};

    #[test]
    fn one_way_gives_itself_back() {
        let own = mixed(20.0);
        let back = Lying::ONE_WAY.mean(&own).unwrap();
        for (a, b) in back
            .stiffness
            .iter()
            .flatten()
            .zip(own.stiffness.iter().flatten())
        {
            assert!((a - b).abs() < 1e-8, "{a} for {b}");
        }
        near(back.grows().unwrap()[0], 19.260_461e-6, 1e-6);
        assert_eq!(back.conductivity, own.conductivity);
    }

    #[test]
    fn every_way_is_even() {
        let own = Lying::EVERY_WAY.mean(&mixed(20.0)).unwrap();
        let c = own.constants().unwrap();
        near(c.young[0], 5823.885_70, 1e-8);
        near(c.poisson[1], 0.315_402_973_9, 1e-8);
        near(c.shear[2], 2213.726_83, 1e-8);
        near(c.shear[0], c.young[2] / (2.0 * (1.0 + c.poisson[0])), 1e-9);
        near(own.grows().unwrap()[2], 50.229_312e-6, 1e-6);
        // Within the bounds of Hashin and Shtrikman.
        let [k, g] = own.even_parts();
        assert!(k > 4377.965 && k < 7873.999 && g > 1655.295 && g < 4394.366);
    }

    #[test]
    fn a_table_between_the_two() {
        let own = Lying::along([0.7, 0.2, 0.1]).mean(&mixed(20.0)).unwrap();
        let c = own.constants().unwrap();
        for (got, want) in c.young.iter().zip([7711.686, 4493.099, 4354.621]) {
            near(*got, want, 1e-6);
        }
        near(c.shear[2], 1965.612, 1e-6);
        near(c.shear[0], 1608.365, 1e-6);
        let grows = own.grows().unwrap();
        for (got, want) in grows.iter().zip([18.336_176, 65.343_454, 79.081_927]) {
            near(*got, 1e-6 * want, 1e-6);
        }
        assert!(Lying::along([0.7, 0.4, -0.1]).mean(&mixed(20.0)).is_none());
        assert!(Lying::along([0.7, 0.2, 0.2]).mean(&mixed(20.0)).is_none());
    }
}
