// SPDX-License-Identifier: AGPL-3.0-or-later
//! The logarithmic strain `E = 1/2 ln C` of a large deformation, and what a
//! stress law in it means for the stress and stiffness of the undeformed
//! body. With it one law serves small and large strains, and a turn of the
//! body changes nothing. Method: Miehe, Apel and Lambrecht 2002.
//! Design: `docs/design/nonlinear.md`, "Large displacements".

use super::tensor::{column, double, eigen, matrix, product, transposed, ENTRY, M3, M6, PAIRS, V6};

/// A stress law at a point: the stress without its mean part, and its change
/// with the strain, `round` times the strain without its mean part and
/// `along` times the part of it along the unit stress `flow`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Answer {
    pub stress: V6,
    pub round: f64,
    pub along: f64,
    pub flow: V6,
}

impl Answer {
    /// The stiffness against strains with engineering shear.
    pub fn stiffness(&self) -> M6 {
        let mut d = [[0.0; 6]; 6];
        for (i, row) in d.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = self.along * self.flow[i] * self.flow[j];
                if i < 3 && j < 3 {
                    *v -= self.round / 3.0;
                }
            }
            row[i] += if i < 3 { self.round } else { 0.5 * self.round };
        }
        d
    }

    /// The same in the axes that are the columns of `q`.
    fn seen_from(&self, q: &M3) -> Answer {
        let back = transposed(q);
        let turn = |v: &V6| column(&product(&product(&back, &matrix(v)), q));
        Answer {
            stress: turn(&self.stress),
            flow: turn(&self.flow),
            ..*self
        }
    }
}

/// `C = Fᵀ F` in its own axes.
pub(super) struct LogStrain {
    c: [f64; 3],
    /// The axes, as columns.
    q: M3,
}

impl LogStrain {
    pub fn new(c: &M3) -> LogStrain {
        let (c, q) = eigen(c);
        LogStrain { c, q }
    }

    /// The strain, with engineering shear.
    pub fn strain(&self) -> V6 {
        let e = self.own();
        let at = |i: usize, j: usize| {
            (0..3)
                .map(|k| self.q[i][k] * e[k] * self.q[j][k])
                .sum::<f64>()
        };
        let mut out = PAIRS.map(|(i, j)| at(i, j));
        out[3..].iter_mut().for_each(|v| *v *= 2.0);
        out
    }

    /// The second Piola-Kirchhoff stress of the stress `answer` that works on
    /// the logarithmic strain, and its change with Green's strain. Without
    /// `stressed` the part of the change that comes from the stress itself is
    /// left out.
    pub fn pulled(&self, answer: &Answer, stressed: bool) -> (V6, M6) {
        let own = answer.seen_from(&self.q);
        self.pulled_own(&own.stress, own.stiffness(), stressed)
    }

    /// As [`LogStrain::pulled`], for any stress and its change with the
    /// strain.
    pub fn pulled_any(&self, stress: &V6, slope: &M6, stressed: bool) -> (V6, M6) {
        let back = transposed(&self.q);
        let own = column(&product(&product(&back, &matrix(stress)), &self.q));
        self.pulled_own(&own, congruent(&lift(&back), slope), stressed)
    }

    /// The strains along the axes.
    pub fn own(&self) -> [f64; 3] {
        self.c.map(|c| 0.5 * c.ln())
    }

    /// As [`LogStrain::pulled`], for a stress and a stiffness in the axes of
    /// the strain.
    pub fn pulled_own(&self, own: &V6, mut d: M6, stressed: bool) -> (V6, M6) {
        let slope = [0, 1, 2].map(|i| [0, 1, 2].map(|j| first(self.c[i], self.c[j])));
        let slopes = PAIRS.map(|(i, j)| slope[i][j]);
        let stress: V6 = std::array::from_fn(|k| slopes[k] * own[k]);
        for (row, a) in d.iter_mut().zip(slopes) {
            row.iter_mut().zip(slopes).for_each(|(v, b)| *v *= a * b);
        }
        if stressed {
            self.add_bend(own, &mut d);
        }
        let up = lift(&self.q);
        let s = up.map(|row| row.iter().zip(&stress).map(|(a, b)| a * b).sum());
        (s, congruent(&up, &d))
    }

    /// Adds the stress on the second derivative of the logarithm.
    fn add_bend(&self, stress: &V6, d: &mut M6) {
        let t = matrix(stress);
        let part = |i: usize, j: usize| if i == j { 1.0 } else { 0.5 };
        for i in 0..3 {
            for j in 0..3 {
                if t[i][j] == 0.0 {
                    continue;
                }
                for k in 0..3 {
                    let bend = second([self.c[i], self.c[k], self.c[j]]);
                    d[ENTRY[i][k]][ENTRY[k][j]] += 4.0 * bend * t[i][j] * part(i, k) * part(k, j);
                }
            }
        }
    }
}

/// `(ln a - ln b) / (a - b)`, also for `a` near `b`.
pub(super) fn first(a: f64, b: f64) -> f64 {
    let x = (a - b) / b;
    if x.abs() < 1e-9 {
        2.0 / (a + b)
    } else {
        x.ln_1p() / (x * b)
    }
}

/// The second divided difference of the logarithm at three points.
fn second(x: [f64; 3]) -> f64 {
    let mut x = x;
    x.sort_by(f64::total_cmp);
    let mean = (x[0] + x[1] + x[2]) / 3.0;
    if x[2] - x[0] > 1e-3 * mean {
        return (first(x[0], x[1]) - first(x[1], x[2])) / (x[0] - x[2]);
    }
    // Taylor about the mean; the linear term vanishes there.
    let d = x.map(|x| (x - mean) / mean);
    let squares: f64 = d.iter().map(|d| d * d).sum();
    let cubes: f64 = d.iter().map(|d| d * d * d).sum();
    (-0.5 - squares / 8.0 + cubes / 15.0) / (mean * mean)
}

/// Turns a stress given in the axes `q` (columns) back: `q s qᵀ` for columns.
pub(super) fn lift(q: &M3) -> M6 {
    PAIRS.map(|(i, j)| {
        PAIRS.map(|(k, l)| {
            let one = q[i][k] * q[j][l];
            if k == l {
                one
            } else {
                one + q[i][l] * q[j][k]
            }
        })
    })
}

/// `a d aᵀ`.
pub(super) fn congruent(a: &M6, d: &M6) -> M6 {
    let times = |x: &M6, y: &M6| -> M6 {
        x.map(|row| std::array::from_fn(|j| (0..6).map(|k| row[k] * y[k][j]).sum()))
    };
    let ad = times(a, d);
    ad.map(|row| std::array::from_fn(|j| (0..6).map(|k| row[k] * a[j][k]).sum()))
}

/// The length of a stress.
pub(super) fn length(s: &V6) -> f64 {
    double(s, s).sqrt()
}
