// SPDX-License-Identifier: AGPL-3.0-or-later
//! The largest eigenvalues `theta` of `M x = theta A x`, for a symmetric
//! positive definite `A` that can be solved and a mass matrix `M`: with
//! `A = K + s M` they are the lowest modes of vibration,
//! `theta = 1 / (omega² + s)`.
//!
//! A band Lanczos method: it starts from several random vectors at once, so
//! it finds each eigenvalue as often as it occurs up to that number, and
//! every new vector is made orthogonal to all the earlier ones. An eigenvalue
//! that occurs more often, or whose vector the start missed, is looked for
//! afterwards among the vectors orthogonal to those found. Design:
//! `docs/design/simulation-core.md`, "Modes".

use crate::{dot, SolveError};
use faer::{Mat, Side};
use std::collections::VecDeque;

/// The two matrices of the problem.
pub trait Pencil {
    /// The number of unknowns.
    fn size(&self) -> usize;
    /// `A⁻¹ b`.
    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError>;
    /// `A⁻¹ b` for several `b`; worth its own way where they can be solved at
    /// the same time.
    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        b.iter().map(|b| self.solve(b)).collect()
    }
    /// `y = M x`.
    fn mass(&self, x: &[f64], y: &mut [f64]);
}

/// An eigenvalue and its vector, of length 1 in `M`.
#[derive(Clone, Debug)]
pub struct Pair {
    pub theta: f64,
    pub vector: Vec<f64>,
}

/// Starting vectors: the largest multiplicity that is found for certain (a
/// solid has pairs from a square or round section, triples from a cube).
const WIDTH: usize = 4;
/// Pairs beyond the wanted ones that must have converged too, so a pair at
/// the end of the list is not missed.
const GUARD: usize = 2;
/// The remainder of a pair, relative to its eigenvalue, that counts as
/// converged. The eigenvalue is then good to about the square of it.
const CONVERGED: f64 = 1e-6;
/// A vector that shrinks by this much is a combination of the others.
const DEPENDENT: f64 = 1e-9;
/// A larger eigenvalue left out must exceed the smallest found by this part.
const LARGER: f64 = 1e-9;
/// The chance that a search for those left out ends and overlooks one.
const OVERLOOKED: f64 = 1e-6;
/// Vectors in such a search at most.
const LONGEST: usize = 240;
/// With the longest search this remainder is enough: what is overlooked then
/// lies hardly above the smallest found.
const PLAIN: f64 = 0.1;

/// Has a search of `done` vectors with the largest approximation `theta`
/// certainly no eigenvalue above `floor` to find? Of `size` unknowns, `k`
/// steps from one random start leave the largest eigenvalue under-estimated
/// by the part `e` with a chance below 1.648 √size exp(-√e (2k - 1))
/// (J. Kuczyński, H. Woźniakowski, SIAM J. Matrix Anal. Appl. 13, 1992,
/// theorem 4.2); all of the [`WIDTH`] starts have to miss it. How small the
/// remainder is says nothing: the vectors settle on another eigenvalue first
/// when the start holds little of the missing one.
fn is_certain(size: usize, done: usize, theta: f64, floor: f64) -> bool {
    let short = 1.0 - theta / floor;
    if short <= 0.0 {
        return false;
    }
    let steps = (done / WIDTH) as f64;
    let one = 1.648 * (size as f64).sqrt() * (-short.sqrt() * (2.0 * steps - 1.0)).exp();
    one.powi(WIDTH as i32) < OVERLOOKED
}

/// Takes the parts along `known` and `basis` (orthonormal in `M`) out of `w`
/// and scales it to length 1. Adds the parts along `basis` to `parts` and
/// returns the length that was left; `None` when that is nothing.
fn orthonormalise(
    p: &impl Pencil,
    w: &mut [f64],
    known: &[&Vec<f64>],
    basis: &[Vec<f64>],
    parts: &mut [f64],
) -> Option<f64> {
    let mut mw = vec![0.0; w.len()];
    let mut first = None;
    // Repeated until a pass takes hardly anything out: then the rest is
    // orthogonal to rounding.
    for _ in 0..6 {
        p.mass(w, &mut mw);
        let before = dot(w, &mw);
        let first = *first.get_or_insert(before);
        if !(before > first * DEPENDENT * DEPENDENT && before.is_finite()) {
            return None;
        }
        let mut removed = 0.0;
        for (i, v) in known.iter().copied().chain(basis).enumerate() {
            let c = dot(v, &mw);
            removed += c * c;
            for (w, v) in w.iter_mut().zip(v) {
                *w -= c * v;
            }
            if i >= known.len() {
                parts[i - known.len()] += c;
            }
        }
        if removed <= 0.5 * before {
            let length = (before - removed).sqrt();
            w.iter_mut().for_each(|x| *x /= length);
            return Some(length);
        }
    }
    None
}

/// `vectors` made orthonormal in the mass of `p`; dependent ones are left
/// out.
pub fn orthonormal(p: &impl Pencil, vectors: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = Vec::with_capacity(vectors.len());
    for mut v in vectors {
        let mut parts = vec![0.0; out.len()];
        if orthonormalise(p, &mut v, &[], &out, &mut parts).is_some() {
            out.push(v);
        }
    }
    out
}

/// The Lanczos vectors so far and the matrix they project the problem on.
struct Basis<'a, P> {
    p: &'a P,
    known: &'a [&'a Vec<f64>],
    vectors: Vec<Vec<f64>>,
    /// Column `j`: the parts of `A⁻¹ M v_j` along the vectors.
    columns: Vec<Vec<f64>>,
    /// The operator applied to the vectors after the last column, solved
    /// ahead because several at once take little longer than one.
    ahead: VecDeque<Vec<f64>>,
    seed: u64,
}

/// The best approximations the basis gives, from the largest on.
struct Ritz {
    theta: Vec<f64>,
    combination: Vec<Vec<f64>>,
    /// The worst remainder relative to its eigenvalue.
    worst: f64,
}

impl<P: Pencil> Basis<'_, P> {
    /// `A⁻¹ M v` of each vector.
    fn operate(&self, vectors: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let weighed = |v: &Vec<f64>| {
            let mut b = vec![0.0; v.len()];
            self.p.mass(v, &mut b);
            b
        };
        let sides: Vec<_> = vectors.iter().map(weighed).collect();
        self.p.solve_all(&sides)
    }

    fn random(&mut self) -> Vec<f64> {
        (0..self.p.size())
            .map(|_| {
                // SplitMix64: the same modes in every run.
                self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut x = self.seed;
                x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                (x ^ (x >> 31)) as f64 / u64::MAX as f64 - 0.5
            })
            .collect()
    }

    /// Adds `count` random vectors; `false` when the basis spans everything.
    fn start(&mut self, count: usize) -> Result<bool, SolveError> {
        let random: Vec<_> = (0..count).map(|_| self.random()).collect();
        let before = self.vectors.len();
        for mut w in self.operate(&random)? {
            let mut parts = vec![0.0; self.vectors.len()];
            if orthonormalise(self.p, &mut w, self.known, &self.vectors, &mut parts).is_some() {
                self.vectors.push(w);
            }
        }
        Ok(self.vectors.len() > before)
    }

    /// Applies the operator to the next vector and keeps what is new.
    fn step(&mut self) -> Result<(), SolveError> {
        if self.ahead.is_empty() {
            self.ahead = self.operate(&self.vectors[self.columns.len()..])?.into();
        }
        let mut w = self.ahead.pop_front().expect("a vector without a column");
        let mut parts = vec![0.0; self.vectors.len()];
        if let Some(length) = orthonormalise(self.p, &mut w, self.known, &self.vectors, &mut parts)
        {
            self.vectors.push(w);
            parts.push(length);
        }
        self.columns.push(parts);
        Ok(())
    }

    fn ritz(&self, wanted: usize) -> Result<Ritz, SolveError> {
        let n = self.columns.len();
        if n == 0 {
            return Ok(Ritz {
                theta: Vec::new(),
                combination: Vec::new(),
                worst: 0.0,
            });
        }
        let entry = |i: usize, j: usize| self.columns[j].get(i).copied().unwrap_or(0.0);
        let t = Mat::from_fn(n, n, |i, j| 0.5 * (entry(i, j) + entry(j, i)));
        let failed = SolveError::NoConvergence(1.0);
        let Ok(eigen) = t.self_adjoint_eigen(Side::Lower) else {
            return Err(failed);
        };
        let mut out = Ritz {
            theta: Vec::new(),
            combination: Vec::new(),
            worst: 0.0,
        };
        for e in (0..n).rev().take(wanted) {
            let theta = eigen.S()[e];
            if !(theta > 0.0 && theta.is_finite()) {
                return Err(failed);
            }
            let y: Vec<f64> = (0..n).map(|i| eigen.U()[(i, e)]).collect();
            let rest: f64 = (n..self.vectors.len())
                .map(|i| (0..n).map(|j| entry(i, j) * y[j]).sum::<f64>().powi(2))
                .sum();
            let remainder = rest.sqrt() / theta;
            // `max` would leave out one that is no number.
            if !remainder.is_finite() {
                return Err(failed);
            }
            out.worst = out.worst.max(remainder);
            out.theta.push(theta);
            out.combination.push(y);
        }
        Ok(out)
    }
}

/// The `count` largest pairs, from the largest on, orthogonal to `known`
/// (eigenvectors found otherwise, orthonormal in `M`, that are not wanted).
/// Fewer only when the problem has no more. Asks `stopped` before each of
/// the solutions, of which it takes a few per pair.
pub fn largest_pairs(
    p: &impl Pencil,
    known: &[Vec<f64>],
    count: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Pair>, SolveError> {
    if known.iter().any(|v| v.len() != p.size()) {
        return Err(SolveError::Shape);
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let own: Vec<&Vec<f64>> = known.iter().collect();
    let pairs = search(p, &own, count, 0.0, stopped)?;
    with_missed(p, known, pairs, count, stopped)
}

/// The `count` largest of `pairs` and those that were left out, which are
/// looked for as long as there is a larger one orthogonal to all of them.
/// `pairs` beyond `count` are known then, so the search has fewer near ones to
/// tell apart.
fn with_missed(
    p: &impl Pencil,
    known: &[Vec<f64>],
    mut pairs: Vec<Pair>,
    count: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Pair>, SolveError> {
    // With fewer than asked for there are no more.
    while let Some(smallest) = pairs.get(count - 1) {
        let floor = smallest.theta * (1.0 + LARGER);
        let found: Vec<&Vec<f64>> = known
            .iter()
            .chain(pairs.iter().map(|q| &q.vector))
            .collect();
        let Some(more) = search(p, &found, 1, floor, stopped)?.pop() else {
            break;
        };
        let at = pairs.partition_point(|q| q.theta >= more.theta);
        pairs.insert(at, more);
    }
    pairs.truncate(count);
    Ok(pairs)
}

/// The `count` largest pairs above `floor`, orthogonal to `known`; without a
/// floor also the next few, which it has to know anyway.
fn search(
    p: &impl Pencil,
    known: &[&Vec<f64>],
    count: usize,
    floor: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Pair>, SolveError> {
    let mut basis = Basis {
        p,
        known,
        vectors: Vec::new(),
        columns: Vec::new(),
        ahead: VecDeque::new(),
        // Every search starts elsewhere: from the starts of an earlier one,
        // whose parts along what was missing are among the found vectors
        // already, it would overlook the same again.
        seed: 1 + (known.len() as u64).wrapping_mul(0x5851_f42d_4c95_7f2d),
    };
    if stopped() {
        return Err(SolveError::Stopped);
    }
    basis.start(WIDTH)?;
    let wanted = if floor > 0.0 { count } else { count + GUARD };
    let limit = if floor > 0.0 { LONGEST } else { 4 * count + 80 };
    let mut check = wanted;
    let ritz = loop {
        if stopped() {
            return Err(SolveError::Stopped);
        }
        let done = basis.columns.len();
        if done == basis.vectors.len() && !basis.start(1)? {
            // The basis spans the whole space: the pairs are exact.
            break basis.ritz(wanted)?;
        }
        basis.step()?;
        let done = done + 1;
        if done >= check || done >= limit {
            let ritz = basis.ritz(wanted)?;
            let largest = ritz.theta.first().copied().unwrap_or(f64::INFINITY);
            let plain = ritz.worst <= PLAIN && largest * (1.0 + ritz.worst) < floor;
            let none = floor > 0.0
                && (is_certain(p.size(), done, largest, floor) || done >= limit && plain);
            if ritz.worst <= CONVERGED || none {
                break ritz;
            }
            if done >= limit {
                return Err(SolveError::NoConvergence(ritz.worst));
            }
            check = done + (done / 10).max(WIDTH);
        }
    };
    let pairs = ritz.theta.into_iter().zip(ritz.combination);
    let pairs = pairs.filter(|(theta, _)| *theta > floor);
    Ok(pairs
        .map(|(theta, y)| {
            let mut vector = vec![0.0; p.size()];
            for (v, c) in basis.vectors.iter().zip(y) {
                for (x, v) in vector.iter_mut().zip(v) {
                    *x += c * v;
                }
            }
            Pair { theta, vector }
        })
        .collect())
}

#[cfg(test)]
#[path = "lanczos_tests.rs"]
mod tests;
