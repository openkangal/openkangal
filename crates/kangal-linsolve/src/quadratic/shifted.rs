// SPDX-License-Identifier: AGPL-3.0-or-later
//! `Q(s) x = b` for one `s`: a sparse factor of what is sparse, and the
//! dampers beside it by a small system of their own (the formula of Sherman,
//! Morrison and Woodbury). Every solution is held against `Q(s)` and refined.

use super::{against, length, Equations};
use crate::complex::{ComplexCsr, ComplexFactor};
use crate::rounding::is_all_there_is;
use crate::supernodal::{Entries, General};
use crate::{DenseLu, SolveError};
use faer::c64;

/// Rounds of refining at most.
const ROUNDS: usize = 8;
/// What may be left of the right side when refining goes no further.
const ENOUGH: f64 = 1e-9;

enum Factor {
    Symmetric(ComplexFactor),
    General(General),
}

/// What the dampers add to a solution: the sparse solutions under each of
/// them, and the small system that couples them.
struct Beside {
    under: Vec<Vec<c64>>,
    small: DenseLu,
}

/// The equations at one `s`, ready for many right sides.
pub struct Shifted<'a> {
    of: &'a Equations<'a>,
    s: c64,
    factor: Factor,
    /// For `Q(s)` and for its conjugate transpose.
    beside: [Option<Beside>; 2],
}

impl<'a> Equations<'a> {
    /// Factorises `Q(s)`.
    pub fn at(&'a self, s: c64, stopped: &dyn Fn() -> bool) -> Result<Shifted<'a>, SolveError> {
        let q = self.of;
        let bytes = q.bytes();
        if bytes > kangal_limits::memory() {
            return Err(SolveError::TooLarge(bytes));
        }
        let entry = |k: usize| s * s * q.mass[k] + s * q.damping[k] + self.stiffness[k];
        let values: Vec<c64> = (0..q.pattern.nnz()).map(entry).collect();
        let factor = match q.symmetric {
            true => {
                let a = ComplexCsr {
                    pattern: &q.pattern,
                    values,
                };
                Factor::Symmetric(q.analysis.factor_complex(&a, stopped)?)
            }
            false => {
                let a = Entries {
                    pattern: &q.pattern,
                    values: &values,
                };
                let own = &q.analysis;
                Factor::General(General::factor(&own.tree, a, &own.place, stopped)?)
            }
        };
        let mut out = Shifted {
            of: self,
            s,
            factor,
            beside: [None, None],
        };
        if !q.pulls.is_empty() && s != c64::default() {
            out.beside[0] = Some(out.beside(false, stopped)?);
            if !q.symmetric {
                out.beside[1] = Some(out.beside(true, stopped)?);
            }
        }
        Ok(out)
    }
}

impl Shifted<'_> {
    /// With the sparse part alone.
    fn sparse(&self, b: &[c64], across: bool) -> Result<Vec<c64>, SolveError> {
        match &self.factor {
            // Its own transpose, so only the conjugate is left to do.
            Factor::Symmetric(f) if across => Ok(conjugate(&f.solve(&conjugate(b))?)),
            Factor::Symmetric(f) => f.solve(b),
            Factor::General(f) => {
                let own = &self.of.of.analysis;
                let mut x = vec![c64::default(); b.len()];
                for (v, &at) in b.iter().zip(own.place.iter()) {
                    x[at] = if across { v.conj() } else { *v };
                }
                f.solve(&own.tree, &mut x, across);
                let out = own.place.iter().map(|&at| match across {
                    true => x[at].conj(),
                    false => x[at],
                });
                Ok(out.collect())
            }
        }
    }

    fn beside(&self, across: bool, stopped: &dyn Fn() -> bool) -> Result<Beside, SolveError> {
        let pulls = &self.of.of.pulls;
        let mut under = Vec::with_capacity(pulls.len());
        for p in pulls {
            let b: Vec<c64> = p.along.iter().map(|d| c64::new(*d, 0.0)).collect();
            under.push(self.sparse(&b, across)?);
        }
        let s = if across { self.s.conj() } else { self.s };
        let mut small = Vec::with_capacity(pulls.len() * pulls.len());
        for (j, x) in under.iter().enumerate() {
            for (i, p) in pulls.iter().enumerate() {
                // Times the size of the damper, which may be 0.
                let own = if i == j { 1.0 } else { 0.0 };
                small.push(against(&p.along, x) * s * p.size + c64::new(own, 0.0));
            }
        }
        Ok(Beside {
            under,
            small: DenseLu::factor(small, pulls.len(), stopped)?,
        })
    }

    fn once(&self, b: &[c64], across: bool) -> Result<Vec<c64>, SolveError> {
        let q = self.of.of;
        if across && q.symmetric {
            return Ok(conjugate(&self.once(&conjugate(b), false)?));
        }
        let mut x = self.sparse(b, across)?;
        if let Some(beside) = &self.beside[usize::from(across)] {
            let s = if across { self.s.conj() } else { self.s };
            let force = |p: &super::Pull| against(&p.along, &x) * s * p.size;
            let mut forces: Vec<c64> = q.pulls.iter().map(force).collect();
            beside.small.solve(&mut forces)?;
            for (f, under) in forces.iter().zip(&beside.under) {
                x.iter_mut().zip(under).for_each(|(x, u)| *x -= *f * *u);
            }
        }
        Ok(x)
    }

    /// Solves `Q(s) x = b`, or `Q(s)ᴴ x = b` when `across`, until at most
    /// `tolerance` of `b` is left, or as little as the numbers allow.
    pub fn solve(&self, b: &[c64], across: bool, tolerance: f64) -> Result<Vec<c64>, SolveError> {
        let size = length(b);
        if size == 0.0 {
            return Ok(vec![c64::default(); b.len()]);
        }
        let mut x = self.once(b, across)?;
        let mut best = f64::INFINITY;
        for _ in 0..ROUNDS {
            let mut left = self.of.value(self.s, &x, across);
            left.iter_mut().zip(b).for_each(|(l, b)| *l = *b - *l);
            let remainder = length(&left) / size;
            if remainder <= tolerance {
                return Ok(x);
            }
            if !(remainder < 0.5 * best) {
                let enough = tolerance.max(ENOUGH);
                let more = || self.once(&left, across);
                let whole = self.of.whole(self.s);
                return match remainder <= enough
                    || is_all_there_is([remainder, size], whole, &x, more)?
                {
                    true => Ok(x),
                    false => Err(SolveError::NoConvergence(remainder)),
                };
            }
            best = remainder;
            let more = self.once(&left, across)?;
            x.iter_mut().zip(more).for_each(|(x, d)| *x += d);
        }
        Err(SolveError::NoConvergence(best))
    }
}

fn conjugate(x: &[c64]) -> Vec<c64> {
    x.iter().map(|v| v.conj()).collect()
}
