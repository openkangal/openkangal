// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices, and scattering parameters from admittances
//! (K. Kurokawa, IEEE Trans. Microw. Theory Tech. 13 (1965) 194, for real
//! references; D. M. Pozar, Microwave Engineering, 4th ed., chapter 4).

use crate::vector::{NOTHING, ONE};
use crate::WaveError;
use faer::c64;

/// A square matrix by rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matrix {
    pub size: usize,
    pub values: Vec<c64>,
}

impl Matrix {
    pub fn zero(size: usize) -> Matrix {
        Matrix {
            size,
            values: vec![NOTHING; size * size],
        }
    }

    pub fn one(size: usize) -> Matrix {
        Matrix::of(size, |i, j| if i == j { ONE } else { NOTHING })
    }

    pub fn of(size: usize, entry: impl Fn(usize, usize) -> c64) -> Matrix {
        let all = (0..size * size).map(|n| entry(n / size, n % size));
        Matrix {
            size,
            values: all.collect(),
        }
    }

    pub fn at(&self, i: usize, j: usize) -> c64 {
        self.values[i * self.size + j]
    }

    pub fn set(&mut self, i: usize, j: usize, v: c64) {
        self.values[i * self.size + j] = v;
    }

    pub fn times(&self, b: &Matrix) -> Matrix {
        let n = self.size;
        let entry = |i, j| (0..n).map(|k| self.at(i, k) * b.at(k, j)).sum();
        Matrix::of(n, entry)
    }

    /// `self⁻¹ b`; `None` when an equation says nothing new.
    pub fn solve(&self, b: &Matrix) -> Option<Matrix> {
        let n = self.size;
        let column = |j: usize| (0..n).map(|i| b.at(i, j)).collect();
        let mut columns: Vec<Vec<c64>> = (0..n).map(column).collect();
        self.solve_columns(&mut columns)?;
        Some(Matrix::of(n, |i, j| columns[j][i]))
    }

    /// Puts `self⁻¹ b` in the place of each column `b`.
    pub(crate) fn solve_columns(&self, columns: &mut [Vec<c64>]) -> Option<()> {
        let n = self.size;
        let mut a = self.clone();
        let size = a.values.iter().fold(0.0f64, |m, v| m.max(v.norm()));
        for k in 0..n {
            let best = (k..n).max_by(|i, j| {
                let of = |i: usize| a.at(i, k).norm();
                of(*i).total_cmp(&of(*j))
            })?;
            // Also ends here for what is no number.
            if !(a.at(best, k).norm() > 1e-15 * size) {
                return None;
            }
            for j in 0..n {
                a.values.swap(k * n + j, best * n + j);
            }
            columns.iter_mut().for_each(|c| c.swap(k, best));
            let over = ONE / a.at(k, k);
            for i in k + 1..n {
                let f = a.at(i, k) * over;
                for j in k..n {
                    let v = a.at(k, j);
                    a.values[i * n + j] -= f * v;
                }
                for c in columns.iter_mut() {
                    let v = c[k];
                    c[i] -= f * v;
                }
            }
        }
        for c in columns {
            for k in (0..n).rev() {
                let sum: c64 = (k + 1..n).map(|j| a.at(k, j) * c[j]).sum();
                c[k] = (c[k] - sum) / a.at(k, k);
            }
            if !c.iter().all(|v| v.re.is_finite() && v.im.is_finite()) {
                return None;
            }
        }
        Some(())
    }

    pub fn inverse(&self) -> Option<Matrix> {
        self.solve(&Matrix::one(self.size))
    }

    /// The largest difference of an entry.
    pub fn off(&self, b: &Matrix) -> f64 {
        let each = self.values.iter().zip(&b.values);
        each.map(|(a, b)| (*a - *b).norm())
            .fold(0.0, kangal_field::larger)
    }
}

/// What comes out of each port for a wave of 1 √W into one of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scattering {
    /// By rows: out of the first, into the second.
    pub s: Matrix,
    /// The current into each port for 1 V at one of them.
    pub admittance: Matrix,
    /// The admittance each port refers to.
    pub refer: Vec<c64>,
    /// Does a wave go through this mode at all?
    pub there: Vec<bool>,
}

/// The scattering parameters `s` with each of `pairs` driven as one: in the
/// place of the first of a pair both against each other, `(a - b) / √2`, in
/// that of the second both together, `(a + b) / √2`. The first refers to
/// twice the resistance of one port, the second to half of it.
pub fn in_pairs(s: &Matrix, pairs: &[[usize; 2]]) -> Matrix {
    let mut turn = Matrix::one(s.size);
    let half = ONE * std::f64::consts::FRAC_1_SQRT_2;
    for [a, b] in pairs {
        turn.set(*a, *a, half);
        turn.set(*a, *b, -half);
        turn.set(*b, *a, half);
        turn.set(*b, *b, half);
    }
    let back = Matrix::of(s.size, |i, j| turn.at(j, i));
    turn.times(s).times(&back)
}

/// Below this |S| counts as nothing, dB.
pub const SILENT: f64 = -200.0;

/// `20 log10 |v|`.
pub fn decibel(v: c64) -> f64 {
    let loud = 20.0 * v.norm().log10();
    // What is no number stays none.
    if loud < SILENT {
        SILENT
    } else {
        loud
    }
}

impl Scattering {
    /// `S = (1 - y)(1 + y)⁻¹` with `y` the admittance over what each port
    /// refers to.
    pub fn from_admittance(
        admittance: Matrix,
        refer: Vec<c64>,
        there: Vec<bool>,
    ) -> Result<Scattering, WaveError> {
        let n = admittance.size;
        let root: Vec<c64> = refer.iter().map(|y| y.sqrt()).collect();
        let y = |i: usize, j: usize| admittance.at(i, j) / (root[i] * root[j]);
        let one = |i: usize, j: usize| if i == j { ONE } else { NOTHING };
        let more = Matrix::of(n, |i, j| one(i, j) + y(i, j));
        let less = Matrix::of(n, |i, j| one(i, j) - y(i, j));
        // Both have the same vectors, so their order does not matter.
        let s = more.solve(&less).ok_or_else(|| {
            WaveError::Solve("the scattering parameters have no single value".into())
        })?;
        Ok(Scattering {
            s,
            admittance,
            refer,
            there,
        })
    }

    /// The admittance of port `i` when the others end in what they refer to.
    pub fn input_admittance(&self, i: usize) -> c64 {
        let r = self.s.at(i, i);
        self.refer[i] * (ONE - r) / (ONE + r)
    }

    /// The strengths of all ports, V, for `power` W that come to port `i`.
    pub fn strengths(&self, i: usize, power: f64) -> Vec<c64> {
        let wave = ONE * (2.0 * power).sqrt();
        (0..self.s.size)
            .map(|p| {
                let own = if p == i { ONE } else { NOTHING };
                (own + self.s.at(p, i)) * wave / self.refer[p].sqrt()
            })
            .collect()
    }

    /// The same seen from other places of the lines before the ports: each
    /// wave is multiplied by its entry of `turns` on its way in and again on
    /// its way out, `e^(γ l)` for a place `l` further in.
    pub fn moved(&self, turns: &[c64]) -> Result<Scattering, WaveError> {
        let n = self.s.size;
        let s = Matrix::of(n, |i, j| self.s.at(i, j) * turns[i] * turns[j]);
        let one = |i: usize, j: usize| if i == j { ONE } else { NOTHING };
        let of = |part: f64| {
            let more = Matrix::of(n, |i, j| one(i, j) + s.at(i, j) * part);
            let less = Matrix::of(n, |i, j| one(i, j) - s.at(i, j) * part);
            more.solve(&less)
        };
        // At the place of a short no admittance is finite: a little beside it.
        let y = of(1.0).or_else(|| of(1.0 - 1e-9)).ok_or_else(|| {
            WaveError::Solve("the scattering parameters have no single value".into())
        })?;
        let root: Vec<c64> = self.refer.iter().map(|y| y.sqrt()).collect();
        Ok(Scattering {
            admittance: Matrix::of(n, |i, j| y.at(i, j) * root[i] * root[j]),
            s,
            refer: self.refer.clone(),
            there: self.there.clone(),
        })
    }

    /// The part of the power into port `i` that comes out of any port.
    pub fn comes_out(&self, i: usize) -> f64 {
        let all = (0..self.s.size).filter(|p| self.there[*p]);
        all.map(|p| self.s.at(p, i).norm_sqr()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::J;

    #[test]
    fn a_matrix_and_its_inverse_make_one() {
        let a = Matrix::of(3, |i, j| {
            c64::new((i * 2 + j) as f64 - 2.0, if i == j { 1.0 } else { -0.3 })
        });
        let one = a.times(&a.inverse().unwrap());
        assert!(one.off(&Matrix::one(3)) < 1e-12);
        assert!(Matrix::of(2, |_, _| ONE).inverse().is_none());
    }

    /// A resistor of 50 ohm between two ports of 50 ohm: S11 = 1/3.
    #[test]
    fn a_resistor_between_two_ports() {
        let g = ONE / 50.0;
        let y = Matrix::of(2, |i, j| if i == j { g } else { -g });
        let s = Scattering::from_admittance(y, vec![g; 2], vec![true; 2]).unwrap();
        assert!((s.s.at(0, 0) - ONE / 3.0).norm() < 1e-14);
        assert!((s.s.at(1, 0) - ONE * 2.0 / 3.0).norm() < 1e-14);
        // It sees 100 ohm.
        assert!((ONE / s.input_admittance(0) - ONE * 100.0).norm() < 1e-10);
        // 1 W comes; 1/9 goes back.
        let v = s.strengths(0, 1.0);
        assert!((v[0].re - (100.0f64).sqrt() * 4.0 / 3.0).abs() < 1e-12);
        assert!((s.comes_out(0) - 5.0 / 9.0).abs() < 1e-14);
    }

    #[test]
    fn a_coil_turns_a_wave_back() {
        let y = Matrix::of(1, |_, _| ONE / (J * 50.0));
        let s = Scattering::from_admittance(y, vec![ONE / 50.0], vec![true]).unwrap();
        assert!((s.s.at(0, 0) - J).norm() < 1e-14);
        assert!(decibel(s.s.at(0, 0)).abs() < 1e-12);
    }

    /// Two coupled wires between ends of 50 ohm: both together see 70 ohm and
    /// 1.2 rad, against each other 40 ohm and 1.1 rad.
    #[test]
    fn a_pair_of_coupled_lines() {
        let line = |z: f64, angle: f64| {
            let (r, (sin, cos)) = (z / 50.0, angle.sin_cos());
            let below = c64::new(2.0 * cos, (r + 1.0 / r) * sin);
            [J * ((r - 1.0 / r) * sin) / below, ONE * 2.0 / below]
        };
        let (even, odd) = (line(70.0, 1.2), line(40.0, 1.1));
        // Ports 0 and 1 at one end, 2 and 3 at the other.
        let entry = |i: usize, j: usize| {
            let across = usize::from(i / 2 != j / 2);
            let sign = if i % 2 == j % 2 { 1.0 } else { -1.0 };
            (even[across] + odd[across] * sign) * 0.5
        };
        let s = Matrix::of(4, entry);
        let pairs = [[0, 1], [2, 3]];
        let m = in_pairs(&s, &pairs);
        for (i, j, re, im) in [
            (0, 0, -0.176094, -0.087440),
            (2, 0, 0.436063, -0.878177),
            (1, 1, 0.285685, 0.105065),
            (3, 1, 0.328784, -0.894006),
            (1, 0, 0.0, 0.0),
        ] {
            assert!((m.at(i, j) - c64::new(re, im)).norm() < 2e-6, "{i} {j}");
        }
        // One wire is longer by 0.1 rad: a part turns over.
        let whole = Scattering {
            s,
            admittance: Matrix::one(4),
            refer: vec![ONE / 50.0; 4],
            there: vec![true; 4],
        };
        let turns = [ONE, ONE, ONE, c64::new(0.0, -0.1).exp()];
        let m = in_pairs(&whole.moved(&turns).unwrap().s, &pairs);
        assert!((decibel(m.at(3, 0)) + 26.195).abs() < 2e-3);
    }

    #[test]
    fn a_short_seen_from_a_quarter_wave_before_it_is_open() {
        let y = Matrix::of(1, |_, _| ONE * 1e9);
        let s = Scattering::from_admittance(y, vec![ONE], vec![true]).unwrap();
        let turn = c64::new(0.0, -std::f64::consts::FRAC_PI_2).exp();
        let moved = s.moved(&[turn]).unwrap();
        assert!((moved.s.at(0, 0) - ONE).norm() < 1e-6);
        assert!(moved.admittance.at(0, 0).norm() < 1e-6);
    }
}
