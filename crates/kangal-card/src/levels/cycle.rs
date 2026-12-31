// SPDX-License-Identifier: AGPL-3.0-or-later
//! One way down the levels and up again, on the processor: the numbers a card
//! computes, for tests and comparisons; and how far the matrix of a level
//! reaches. Design: `docs/design/card.md`, "Levels".

use super::sliced::Sliced;
use super::{Levels, SMOOTHED};

/// The factors of the smoother for a matrix whose eigenvalues end at
/// `reach`: the step `d` becomes `a d + b r`, the first one `b r`.
///
/// Chebyshev polynomials on the upper part of the eigenvalues; what lies
/// below is the work of the coarser level (M. Adams et al., J. Comput. Phys.
/// 188, 2003).
pub fn smoother(reach: f32) -> [[f32; 2]; SMOOTHED] {
    /// The part of the eigenvalues that is smoothed, as a ratio.
    const RATIO: f32 = 20.0;
    let (upper, lower) = (reach, reach / RATIO);
    let (middle, half) = (0.5 * (upper + lower), 0.5 * (upper - lower));
    let sigma = middle / half;
    let mut rho = 1.0 / sigma;
    let mut out = [[0.0, 1.0 / middle]; SMOOTHED];
    for f in out.iter_mut().skip(1) {
        let next = 1.0 / (2.0 * sigma - rho);
        *f = [next * rho, 2.0 * next / half];
        rho = next;
    }
    out
}

fn dot(a: &[f32], b: &[f32]) -> f64 {
    (a.iter().zip(b))
        .map(|(a, b)| f64::from(*a) * f64::from(*b))
        .sum()
}

/// `out = d r`, with a block of `width` squared numbers for each row.
fn by_blocks(d: &[f32], width: usize, r: &[f32], out: &mut [f32]) {
    let rows = r.chunks_exact(width).zip(out.chunks_exact_mut(width));
    for ((r, out), d) in rows.zip(d.chunks_exact(width * width)) {
        for (out, d) in out.iter_mut().zip(d.chunks_exact(width)) {
            *out = d.iter().zip(r).map(|(d, r)| d * r).sum();
        }
    }
}

/// The largest eigenvalue of `inverse a`, rather a little more: what some
/// steps of conjugate gradients know of it (their factors are the matrix of
/// Lanczos).
pub fn reach(a: &Sliced, inverse: &[f32]) -> f32 {
    const STEPS: usize = 12;
    const MARGIN: f64 = 1.06;
    let n = a.rows * a.high;
    // Any vector that is not special will do; the same in every run.
    let mut state = 0x9e37_79b9_u32;
    let mut r: Vec<f32> = (0..n)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 - 0.5
        })
        .collect();
    let (mut z, mut q) = (vec![0.0f32; n], vec![0.0f32; n]);
    by_blocks(inverse, a.high, &r, &mut z);
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let (mut diagonal, mut beside) = (Vec::new(), Vec::new());
    let mut before = 0.0;
    for _ in 0..STEPS {
        a.times(1.0, &p, 0.0, &mut q);
        let pq = dot(&p, &q);
        if !(pq > 0.0 && rz > 0.0) {
            break;
        }
        let alpha = rz / pq;
        diagonal.push(1.0 / alpha + before);
        for i in 0..n {
            r[i] -= alpha as f32 * q[i];
        }
        by_blocks(inverse, a.high, &r, &mut z);
        let new = dot(&r, &z);
        let beta = new / rz;
        rz = new;
        beside.push(beta.max(0.0).sqrt() / alpha);
        before = beta / alpha;
        for i in 0..n {
            p[i] = z[i] + beta as f32 * p[i];
        }
    }
    (MARGIN * largest(&diagonal, &beside)) as f32
}

/// The largest eigenvalue of a tridiagonal matrix, by halving: above it no
/// pivot of `x - T` is negative.
fn largest(diagonal: &[f64], beside: &[f64]) -> f64 {
    let b = |i: usize| match i + 1 < diagonal.len() {
        true => beside[i],
        false => 0.0,
    };
    let bound = |i: usize| diagonal[i].abs() + b(i) + if i > 0 { b(i - 1) } else { 0.0 };
    let (mut low, mut high) = (0.0, (0..diagonal.len()).map(bound).fold(0.0, f64::max));
    for _ in 0..50 {
        let x = 0.5 * (low + high);
        let mut pivot = 1.0;
        let above = diagonal.iter().enumerate().all(|(i, d)| {
            let left = if i > 0 { b(i - 1).powi(2) / pivot } else { 0.0 };
            pivot = x - d - left;
            pivot > 0.0
        });
        if above {
            high = x;
        } else {
            low = x;
        }
    }
    high
}

/// The levels run on the processor.
pub struct Cycle<'a>(pub &'a Levels);

impl Cycle<'_> {
    /// `z = M r`, in the axes and the order of the finest level.
    pub fn apply(&self, r: &[f32], z: &mut [f32]) {
        self.level(0, r.to_vec(), z);
    }

    fn level(&self, at: usize, mut r: Vec<f32>, z: &mut [f32]) {
        let Some(level) = self.0.steps.get(at) else {
            let n = self.0.last_size;
            for (z, row) in z.iter_mut().zip(self.0.last.chunks_exact(n.max(1))) {
                *z = row.iter().zip(&r).map(|(a, r)| a * r).sum();
            }
            return;
        };
        z.fill(0.0);
        let (mut d, mut step) = (vec![0.0; r.len()], vec![0.0; r.len()]);
        let mut smooth = |d: &mut [f32], r: &mut [f32], z: &mut [f32], last: bool| {
            let factors = smoother(level.reach);
            for (k, [a, b]) in factors.into_iter().enumerate() {
                by_blocks(&level.inverse, level.matrix.high, r, &mut step);
                for i in 0..r.len() {
                    d[i] = if k == 0 { 0.0 } else { a * d[i] } + b * step[i];
                    z[i] += d[i];
                }
                if k + 1 < SMOOTHED || !last {
                    level.matrix.times(-1.0, d, 1.0, r);
                }
            }
        };
        smooth(&mut d, &mut r, z, false);
        let coarse = level.down.rows * level.down.high;
        let (mut below, mut moved) = (vec![0.0; coarse], vec![0.0; coarse]);
        level.down.times(1.0, &r, 0.0, &mut below);
        self.level(at + 1, below, &mut moved);
        level.up.times(1.0, &moved, 0.0, &mut d);
        z.iter_mut().zip(&d).for_each(|(z, d)| *z += d);
        level.matrix.times(-1.0, &d, 1.0, &mut r);
        smooth(&mut d, &mut r, z, true);
    }

    /// Conjugate gradients in single precision, in the axes and the order
    /// of the finest level: `z` near `A⁻¹ r`, and the energy of `r` at the
    /// start with the number of rounds.
    pub fn solve(&self, r: &[f32], z: &mut [f32], part: f32, most: usize) -> (f64, usize) {
        let a = match self.0.steps.first() {
            Some(level) => &level.matrix,
            None => {
                self.apply(r, z);
                return (dot(r, z), 1);
            }
        };
        z.fill(0.0);
        let n = r.len();
        let mut r = r.to_vec();
        let (mut m, mut q) = (vec![0.0; n], vec![0.0; n]);
        self.apply(&r, &mut m);
        let mut p = m.clone();
        let first = dot(&r, &m);
        let mut rz = first;
        for round in 1..=most {
            a.times(1.0, &p, 0.0, &mut q);
            let pq = dot(&p, &q);
            // Also when it is not a number.
            if !(pq > 0.0 && rz > 0.0) {
                return (first, round);
            }
            let alpha = (rz / pq) as f32;
            for i in 0..n {
                z[i] += alpha * p[i];
                r[i] -= alpha * q[i];
            }
            self.apply(&r, &mut m);
            let new = dot(&r, &m);
            if new <= f64::from(part * part) * first {
                return (first, round);
            }
            let beta = (new / rz) as f32;
            rz = new;
            for i in 0..n {
                p[i] = m[i] + beta * p[i];
            }
        }
        (first, most)
    }
}
