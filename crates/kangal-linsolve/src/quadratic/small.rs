// SPDX-License-Identifier: AGPL-3.0-or-later
//! The answer to one force that swings with very many frequencies: a few
//! solutions of the full equations and their slopes span a small space that
//! holds the answers between them too (after Z. Bai, Appl. Numer. Math. 43,
//! 2002, 9). How good it is, is measured with the full equations, and where
//! it is worst a solution more is taken.

use super::{length, Equations, Quadratic};
use crate::{dot, DenseLu, SolveError};
use faer::c64;

/// What may be left of the force at any place that is looked at.
const GOOD: f64 = 1e-6;
/// Places looked at in each round.
const LOOKS: usize = 20;
/// Full solutions at most.
const MOST: usize = 60;
/// Of a full solution.
const SOLVED: f64 = 1e-10;
/// A vector that shrinks by this much says nothing new.
const SAME: f64 = 1e-10;

/// A frequency (rad/s) with the factors of the parts of the stiffness there.
pub type Place = (f64, Vec<c64>);

/// The equations on a small space.
pub struct Small {
    /// Of length 1 and square to each other; an answer is their sum with the
    /// numbers [`Small::answer`] gives.
    pub vectors: Vec<Vec<f64>>,
    /// Full solutions that were made.
    pub solutions: usize,
    /// The most that was left of the force where it was looked at.
    pub remainder: f64,
    /// By columns, one row and column for each vector.
    mass: Vec<Vec<f64>>,
    damping: Vec<Vec<f64>>,
    parts: Vec<Vec<Vec<f64>>>,
    force: Vec<f64>,
}

impl Quadratic {
    /// The small space for the answers to `force` at `places`, which rise.
    pub fn small(
        &self,
        places: &[Place],
        force: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Small, SolveError> {
        if force.len() != self.size() {
            return Err(SolveError::Shape);
        }
        let mut out = Small {
            vectors: Vec::new(),
            solutions: 0,
            remainder: 0.0,
            mass: Vec::new(),
            damping: Vec::new(),
            parts: vec![Vec::new(); self.parts.len()],
            force: Vec::new(),
        };
        let size = dot(force, force).sqrt();
        if size == 0.0 || places.is_empty() {
            return Ok(out);
        }
        let whole: Vec<c64> = force.iter().map(|f| c64::new(*f, 0.0)).collect();
        let last = places.len() - 1;
        let mut taken: Vec<usize> = Vec::new();
        let mut next = vec![0, last / 2, last];
        next.dedup();
        loop {
            for i in next.drain(..) {
                out.take_in(self, &places[i], &whole, force, stopped)?;
                taken.push(i);
            }
            // Other places in every round, and never one that was taken.
            let shift = taken.len() * 7;
            let looks = LOOKS.min(places.len());
            let mut worst = (0.0, None);
            for k in 0..looks {
                if stopped() {
                    return Err(SolveError::Stopped);
                }
                let i = ((k * places.len() + shift) / looks) % places.len();
                if taken.contains(&i) {
                    continue;
                }
                let left = out.left(self, &places[i], &whole)? / size;
                if !(left <= worst.0) {
                    worst = (left, Some(i));
                }
            }
            out.remainder = worst.0;
            match worst {
                (left, Some(i)) if !(left <= GOOD) => {
                    if taken.len() >= MOST {
                        return Err(SolveError::NoConvergence(left));
                    }
                    next.push(i);
                }
                _ => return Ok(out),
            }
        }
    }
}

impl Small {
    /// Adds the solution at a place and its slope.
    fn take_in(
        &mut self,
        q: &Quadratic,
        (omega, factors): &Place,
        whole: &[c64],
        force: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), SolveError> {
        let equations = q.with(factors)?;
        let s = c64::new(0.0, *omega);
        let own = equations.at(s, stopped)?;
        let v = own.solve(whole, false, SOLVED)?;
        let moved = equations.times([s * 2.0, c64::new(1.0, 0.0), c64::default()], &v, false);
        let slope = own.solve(&moved, false, SOLVED)?;
        self.solutions += 1;
        for x in [&v, &slope] {
            self.add(q, x.iter().map(|x| x.re).collect(), force);
            self.add(q, x.iter().map(|x| x.im).collect(), force);
        }
        Ok(())
    }

    /// Adds what is new in `w`.
    fn add(&mut self, q: &Quadratic, mut w: Vec<f64>, force: &[f64]) {
        let before = dot(&w, &w).sqrt();
        for _ in 0..2 {
            for v in &self.vectors {
                let part = dot(v, &w);
                w.iter_mut().zip(v).for_each(|(w, v)| *w -= part * v);
            }
        }
        let left = dot(&w, &w).sqrt();
        if !(left > SAME * before && left.is_finite()) {
            return;
        }
        w.iter_mut().for_each(|w| *w /= left);
        self.vectors.push(w);
        let all = &self.vectors;
        let w = &all[all.len() - 1];
        let grow = |of: &mut Vec<Vec<f64>>, column: Vec<f64>, row: Vec<f64>| {
            for (own, v) in of.iter_mut().zip(&row) {
                own.push(*v);
            }
            of.push(column);
        };
        // `vᵀ A w` for the new column, `wᵀ A v` for the new row.
        let both = |values: &[f64]| -> (Vec<f64>, Vec<f64>) {
            let right = q.apply(values, w, false);
            let left = q.apply(values, w, true);
            let column = all.iter().map(|v| dot(v, &right)).collect();
            let row = all.iter().map(|v| dot(v, &left)).collect();
            (column, row)
        };
        let (column, row) = both(&q.mass);
        grow(&mut self.mass, column, row);
        for (of, values) in self.parts.iter_mut().zip(&q.parts) {
            let (column, row) = both(values);
            grow(of, column, row);
        }
        let (mut column, mut row) = both(&q.damping);
        for p in &q.pulls {
            let own = p.size * dot(&p.along, w);
            for (i, v) in all.iter().enumerate() {
                let more = own * dot(&p.along, v);
                column[i] += more;
                row[i] += more;
            }
        }
        grow(&mut self.damping, column, row);
        self.force.push(dot(w, force));
    }

    /// What is left of the force at a place when the small answer is put into
    /// the full equations.
    fn left(
        &self,
        q: &Quadratic,
        (omega, factors): &Place,
        whole: &[c64],
    ) -> Result<f64, SolveError> {
        let z = self.answer(*omega, factors)?;
        let mut x = vec![c64::default(); whole.len()];
        for (v, z) in self.vectors.iter().zip(&z) {
            x.iter_mut().zip(v).for_each(|(x, v)| *x += *z * *v);
        }
        let equations: Equations = q.with(factors)?;
        let mut left = equations.value(c64::new(0.0, *omega), &x, false);
        left.iter_mut().zip(whole).for_each(|(l, f)| *l -= *f);
        Ok(length(&left))
    }

    /// How much of each vector is in the answer to the force swinging with
    /// `omega`, rad/s; `factors` of the parts of the stiffness there.
    pub fn answer(&self, omega: f64, factors: &[c64]) -> Result<Vec<c64>, SolveError> {
        let n = self.vectors.len();
        if n == 0 {
            return Ok(Vec::new());
        }
        if factors.len() != self.parts.len() {
            return Err(SolveError::Shape);
        }
        let mut a = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let real = -omega * omega * self.mass[j][i];
                let mut own = c64::new(real, omega * self.damping[j][i]);
                for (part, by) in self.parts.iter().zip(factors) {
                    own += *by * part[j][i];
                }
                a.push(own);
            }
        }
        let mut z: Vec<c64> = self.force.iter().map(|f| c64::new(*f, 0.0)).collect();
        DenseLu::factor(a, n, &crate::never)?.solve(&mut z)?;
        Ok(z)
    }
}
