// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices: what a condensed part is, several of them together,
//! and their motions.

use crate::CondenseError;
use faer::{Mat, Side};

/// A full square matrix, row by row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Full {
    pub size: usize,
    pub values: Vec<f64>,
}

impl Full {
    pub fn zero(size: usize) -> Full {
        Full {
            size,
            values: vec![0.0; size * size],
        }
    }

    pub fn of(size: usize, of: impl Fn(usize, usize) -> f64) -> Full {
        let all = (0..size * size).map(|k| of(k / size, k % size));
        Full {
            size,
            values: all.collect(),
        }
    }

    pub fn at(&self, r: usize, c: usize) -> f64 {
        self.values[r * self.size + c]
    }

    pub fn add(&mut self, r: usize, c: usize, v: f64) {
        self.values[r * self.size + c] += v;
    }

    pub fn times(&self, x: &[f64]) -> Vec<f64> {
        let rows = self.values.chunks_exact(self.size.max(1));
        rows.map(|r| r.iter().zip(x).map(|(a, x)| a * x).sum())
            .collect()
    }

    /// The largest difference from its mirror image, over the largest number.
    pub fn unevenness(&self) -> f64 {
        let n = self.size;
        let off = (0..n * n).map(|k| (self.at(k / n, k % n) - self.at(k % n, k / n)).abs());
        let off = kangal_field::largest(off);
        let most = kangal_field::largest(self.values.iter().map(|v| v.abs()));
        if off == 0.0 {
            0.0
        } else {
            off / most
        }
    }

    /// The products of `columns` with what `a` makes of them.
    pub(crate) fn between(columns: &[Vec<f64>], a: &kangal_linsolve::Csr) -> Full {
        let n = columns.len();
        let mut out = Full::zero(n);
        for (j, c) in columns.iter().enumerate() {
            let felt = crate::part::times(a, c);
            for (i, other) in columns.iter().enumerate().take(j + 1) {
                let v = crate::part::dot(other, &felt);
                out.values[i * n + j] = v;
                out.values[j * n + i] = v;
            }
        }
        out
    }
}

/// A part among others: its matrices, and the number each of its unknowns has
/// in the whole.
#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    pub stiffness: &'a Full,
    pub mass: &'a Full,
    pub numbers: &'a [usize],
}

/// Stiffness and mass of `size` unknowns of which each member has some:
/// members that share a number are joined there.
pub fn join(size: usize, members: &[Member]) -> Result<[Full; 2], CondenseError> {
    let mut out = [Full::zero(size), Full::zero(size)];
    for m in members {
        let n = m.numbers.len();
        let fits = m.stiffness.size == n && m.mass.size == n;
        if !fits || m.numbers.iter().any(|k| *k >= size) {
            return Err(CondenseError::BadInput("the numbers of a part"));
        }
        for (own, all) in [m.stiffness, m.mass].into_iter().zip(&mut out) {
            for (i, r) in m.numbers.iter().enumerate() {
                for (j, c) in m.numbers.iter().enumerate() {
                    all.add(*r, *c, own.at(i, j));
                }
            }
        }
    }
    Ok(out)
}

/// The motions of `K x = w² M x` by rising `w²`, with the vectors of length 1
/// in `M`, which must be positive. What moves without a force has a `w²` near
/// 0, on either side of it.
pub fn swings(k: &Full, m: &Full) -> Result<(Vec<f64>, Vec<Vec<f64>>), CondenseError> {
    const NO_MASS: CondenseError =
        CondenseError::BadInput("a mass that is not above zero in every motion");
    let n = m.size;
    if k.size != n {
        return Err(CondenseError::BadInput("matrices of different sizes"));
    }
    if n == 0 {
        return Ok((Vec::new(), Vec::new()));
    }
    let scale: Vec<f64> = (0..n).map(|i| m.at(i, i).sqrt().recip()).collect();
    if !scale.iter().all(|s| s.is_finite()) {
        return Err(NO_MASS);
    }
    let failed = |_| CondenseError::Solve("the motions did not settle".into());
    let even = Mat::from_fn(n, n, |i, j| {
        0.5 * scale[i] * (m.at(i, j) + m.at(j, i)) * scale[j]
    });
    let mass = even.self_adjoint_eigen(Side::Lower).map_err(failed)?;
    let value = |i: usize| mass.S()[i];
    if !(value(0) > 1e-14 * value(n - 1)) {
        return Err(NO_MASS);
    }
    let root = Mat::from_fn(n, n, |i, j| scale[i] * mass.U()[(i, j)] / value(j).sqrt());
    let stiff = Mat::from_fn(n, n, |i, j| 0.5 * (k.at(i, j) + k.at(j, i)));
    let reduced = root.transpose() * &stiff * &root;
    let found = reduced.self_adjoint_eigen(Side::Lower).map_err(failed)?;
    let vectors = &root * found.U();
    let squares = (0..n).map(|i| found.S()[i]).collect();
    let column = |j: usize| (0..n).map(|i| vectors[(i, j)]).collect();
    Ok((squares, (0..n).map(column).collect()))
}

/// The damping that slows every motion of `k` and `m` by the same `ratio` of
/// the critical one; what moves without a force is not slowed.
pub fn damping(k: &Full, m: &Full, ratio: f64) -> Result<Full, CondenseError> {
    if !(ratio >= 0.0 && ratio.is_finite()) {
        return Err(CondenseError::BadInput("the damping"));
    }
    let mut out = Full::zero(m.size);
    if ratio == 0.0 {
        return Ok(out);
    }
    let (squares, vectors) = swings(k, m)?;
    for (square, vector) in squares.iter().zip(&vectors) {
        let by = 2.0 * ratio * square.max(0.0).sqrt();
        let felt = m.times(vector);
        for (r, a) in felt.iter().enumerate() {
            for (c, b) in felt.iter().enumerate() {
                out.add(r, c, by * a * b);
            }
        }
    }
    Ok(out)
}
