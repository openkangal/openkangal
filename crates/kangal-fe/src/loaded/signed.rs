// SPDX-License-Identifier: AGPL-3.0-or-later
//! The eigenvalues of `G x = theta A x` at both ends, for a symmetric positive
//! definite `A` that can be solved and any symmetric `G`: the smallest load
//! factors `1 / theta` for the load as given and for the load turned round.
//!
//! A band Lanczos method like that of `kangal-linsolve`, with one difference:
//! `G` is no mass (some of it is negative), so lengths are measured in `A`.
//! The eigenvalues between the ends crowd at zero and are never looked at:
//! what lies below `ignored` counts as none. Those that the search left out are
//! looked for among the vectors orthogonal to the found ones, as there.

use faer::{Mat, Side};
use kangal_linsolve::SolveError;

/// The two matrices.
pub trait SignedPencil {
    fn size(&self) -> usize;
    /// `A⁻¹ b` for several `b`.
    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError>;
    /// `y = A x`.
    fn metric(&self, x: &[f64], y: &mut [f64]);
    /// `y = G x`.
    fn load(&self, x: &[f64], y: &mut [f64]);
}

/// How many pairs from each end, and what is too small to count.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub positive: usize,
    pub negative: usize,
    pub ignored: f64,
}

/// An eigenvalue and its vector, of length 1 in `A`.
pub struct SignedPair {
    pub theta: f64,
    pub vector: Vec<f64>,
}

/// What was found.
pub struct Ends {
    /// By falling size, the positive ones first.
    pub pairs: Vec<SignedPair>,
    /// Every pair asked for is there or is known not to exist.
    pub complete: bool,
}

/// Starting vectors: the largest multiplicity that is found for certain.
const WIDTH: usize = 4;
/// Pairs beyond the wanted ones that must have settled too.
const GUARD: usize = 2;
/// The remainder of a pair over its eigenvalue that counts as settled.
const CONVERGED: f64 = 1e-6;
/// A vector that shrinks by this much is a combination of the others.
const DEPENDENT: f64 = 1e-9;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The vectors so far. `A⁻¹ G` of the first `columns.len()` of them is known
/// by its parts along all.
struct Basis<'a, P> {
    p: &'a P,
    /// Pairs found before, which are left out.
    known: &'a [&'a SignedPair],
    vectors: Vec<Vec<f64>>,
    columns: Vec<Vec<f64>>,
    seed: u64,
}

/// An approximation from the basis.
struct Ritz {
    theta: f64,
    combination: Vec<f64>,
    /// What is left of the equation, in the unit of `theta`.
    rest: f64,
}

impl Ritz {
    /// Good enough, or for certain too small to count.
    fn is_settled(&self, ignored: f64) -> bool {
        self.rest <= CONVERGED * self.theta.abs() || self.theta.abs() + self.rest < ignored
    }
}

impl<P: SignedPencil> Basis<'_, P> {
    /// Takes the parts along the basis out of `w` and adds it with length 1.
    /// Returns the parts, the length last when something was left.
    fn take(&mut self, mut w: Vec<f64>) -> Vec<f64> {
        let mut parts = vec![0.0; self.vectors.len()];
        let mut aw = vec![0.0; w.len()];
        let mut first = None;
        // Until a pass takes hardly anything out: then the rest is
        // orthogonal to rounding.
        for _ in 0..6 {
            self.p.metric(&w, &mut aw);
            let before = dot(&w, &aw);
            let first = *first.get_or_insert(before);
            if !(before > first * DEPENDENT * DEPENDENT && before.is_finite()) {
                return parts;
            }
            let mut removed = 0.0;
            for known in self.known {
                let c = dot(&known.vector, &aw);
                removed += c * c;
                (w.iter_mut().zip(&known.vector)).for_each(|(w, v)| *w -= c * v);
            }
            for (part, v) in parts.iter_mut().zip(&self.vectors) {
                let c = dot(v, &aw);
                removed += c * c;
                *part += c;
                w.iter_mut().zip(v).for_each(|(w, v)| *w -= c * v);
            }
            if removed <= 0.5 * before {
                let length = (before - removed).sqrt();
                w.iter_mut().for_each(|x| *x /= length);
                self.vectors.push(w);
                parts.push(length);
                return parts;
            }
        }
        parts
    }

    fn operate(&self, vectors: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let loaded = |v: &Vec<f64>| {
            let mut b = vec![0.0; v.len()];
            self.p.load(v, &mut b);
            b
        };
        self.p
            .solve_all(&vectors.iter().map(loaded).collect::<Vec<_>>())
    }

    /// Adds random vectors; `false` when the basis spans all that `G` moves.
    fn start(&mut self) -> Result<bool, SolveError> {
        let size = self.p.size();
        let random: Vec<Vec<f64>> = (0..WIDTH).map(|_| self.random(size)).collect();
        let before = self.vectors.len();
        for w in self.operate(&random)? {
            self.take(w);
        }
        Ok(self.vectors.len() > before)
    }

    fn random(&mut self, size: usize) -> Vec<f64> {
        (0..size)
            .map(|_| {
                // Xorshift: the same result in every run.
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 7;
                self.seed ^= self.seed << 17;
                (self.seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
            })
            .collect()
    }

    /// Applies the operator to all vectors that have no column yet.
    fn step(&mut self) -> Result<(), SolveError> {
        let done = self.columns.len();
        for w in self.operate(&self.vectors[done..])? {
            let parts = self.take(w);
            self.columns.push(parts);
        }
        Ok(())
    }

    /// The best approximations from both ends.
    fn ritz(&self, wanted: &Wanted, more: usize) -> Result<Vec<Ritz>, SolveError> {
        let n = self.columns.len();
        let entry = |i: usize, j: usize| self.columns[j].get(i).copied().unwrap_or(0.0);
        let t = Mat::from_fn(n, n, |i, j| 0.5 * (entry(i, j) + entry(j, i)));
        let eigen =
            (t.self_adjoint_eigen(Side::Lower)).map_err(|_| SolveError::NoConvergence(1.0))?;
        let of = |e: usize| {
            let y: Vec<f64> = (0..n).map(|i| eigen.U()[(i, e)]).collect();
            let rest: f64 = (n..self.vectors.len())
                .map(|i| (0..n).map(|j| entry(i, j) * y[j]).sum::<f64>().powi(2))
                .sum();
            Ritz {
                theta: eigen.S()[e],
                combination: y,
                rest: rest.sqrt(),
            }
        };
        let count = |asked: usize| if asked == 0 { 0 } else { asked + more };
        let above = (0..n).rev().take(count(wanted.positive)).map(of);
        let below = (0..n).take(count(wanted.negative)).map(of);
        let above = above.filter(|r| r.theta > 0.0);
        Ok(above.chain(below.filter(|r| r.theta < 0.0)).collect())
    }

    fn vector(&self, r: &Ritz) -> Vec<f64> {
        let mut out = vec![0.0; self.p.size()];
        for (v, c) in self.vectors.iter().zip(&r.combination) {
            out.iter_mut().zip(v).for_each(|(o, v)| *o += c * v);
        }
        out
    }
}

/// The pairs of largest size from each end. Asks `stopped` before each round
/// of solutions, of which it takes a few per pair.
pub fn ends(
    p: &impl SignedPencil,
    wanted: Wanted,
    stopped: &dyn Fn() -> bool,
) -> Result<Ends, SolveError> {
    let mut found = search(p, &[], wanted, stopped)?;
    let (mut above, mut below): (Vec<_>, Vec<_>) =
        found.pairs.into_iter().partition(|q| q.theta > 0.0);
    found.complete &= add_missed(p, &mut above, wanted, true, stopped)?;
    found.complete &= add_missed(p, &mut below, wanted, false, stopped)?;
    above.append(&mut below);
    found.pairs = above;
    Ok(found)
}

/// Adds to `pairs`, all of one end, those that were left out: as long as there
/// is a larger one orthogonal to them it takes the place of the smallest.
/// `false` when that did not become clear.
fn add_missed(
    p: &impl SignedPencil,
    pairs: &mut Vec<SignedPair>,
    wanted: Wanted,
    positive: bool,
    stopped: &dyn Fn() -> bool,
) -> Result<bool, SolveError> {
    /// By this part a pair left out must exceed the smallest found.
    const LARGER: f64 = 1e-9;
    let asked = if positive {
        wanted.positive
    } else {
        wanted.negative
    };
    // Fewer than asked for: all that count, or the search has not settled.
    while let Some(smallest) = pairs.last().filter(|_| pairs.len() == asked) {
        let next = Wanted {
            positive: usize::from(positive),
            negative: usize::from(!positive),
            ignored: smallest.theta.abs() * (1.0 + LARGER),
        };
        let found = match search(p, &pairs.iter().collect::<Vec<_>>(), next, stopped) {
            Err(SolveError::NoConvergence(_)) => return Ok(false),
            found => found?,
        };
        let Some(more) = found.pairs.into_iter().next() else {
            return Ok(found.complete);
        };
        pairs.pop();
        let at = pairs.partition_point(|q| q.theta.abs() >= more.theta.abs());
        pairs.insert(at, more);
    }
    Ok(true)
}

/// The pairs of largest size from each end that are orthogonal to `known`.
fn search(
    p: &impl SignedPencil,
    known: &[&SignedPair],
    wanted: Wanted,
    stopped: &dyn Fn() -> bool,
) -> Result<Ends, SolveError> {
    let mut basis = Basis {
        p,
        known,
        vectors: Vec::new(),
        columns: Vec::new(),
        seed: 0x9E37_79B9_7F4A_7C15,
    };
    let limit = 4 * (wanted.positive + wanted.negative) + 120;
    let mut check = 2 * (wanted.positive + wanted.negative + GUARD);
    let mut whole = false;
    let ritz = loop {
        if stopped() {
            return Err(SolveError::Stopped);
        }
        if basis.columns.len() == basis.vectors.len() && !basis.start()? {
            whole = true;
        } else {
            basis.step()?;
        }
        let done = basis.columns.len();
        if done == 0 {
            // The load gives no stress at all.
            break Vec::new();
        }
        if whole || done >= check {
            let ritz = basis.ritz(&wanted, GUARD)?;
            let settled = ritz.iter().all(|r| r.is_settled(wanted.ignored));
            if whole || settled || done >= limit {
                break ritz;
            }
            check = done + (done / 10).max(WIDTH);
        }
    };
    let counts = |r: &Ritz| r.theta.abs() >= wanted.ignored;
    let good = |r: &Ritz| whole || r.is_settled(wanted.ignored);
    let mut out = Ends {
        pairs: Vec::new(),
        complete: true,
    };
    for (sign, asked) in [(1.0, wanted.positive), (-1.0, wanted.negative)] {
        let own = ritz.iter().filter(|r| r.theta * sign > 0.0).take(asked);
        for r in own {
            if !good(r) {
                // Those after it are no better.
                out.complete = false;
                break;
            }
            if counts(r) {
                out.pairs.push(SignedPair {
                    theta: r.theta,
                    vector: basis.vector(r),
                });
            }
        }
    }
    match ritz.first() {
        Some(r) if out.pairs.is_empty() && !out.complete => {
            Err(SolveError::NoConvergence(r.rest / r.theta.abs()))
        }
        _ => Ok(out),
    }
}

#[cfg(test)]
#[path = "signed_tests.rs"]
mod tests;
