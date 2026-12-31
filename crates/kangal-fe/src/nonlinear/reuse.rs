// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corrections that go without a factor of their own. Factorising takes most
//! of the time of a correction and solving with a factor little, so the
//! equations of the present stiffness are solved by conjugate gradients with
//! an earlier factor to guide them. The correction is the same as with a new
//! factor, up to `CLOSE`. Design: `docs/design/nonlinear.md`, "Equations".

use kangal_linsolve::{pcg_with, Cholesky, Csr, Operator, Preconditioner, SolveError};

/// The remainder of the equations against their right side.
const CLOSE: f64 = 1e-8;
/// Steps in time whose masses count alike up to this are of one length.
const ALIKE: f64 = 1e-9;
/// Rounds that are always tried, and the most: far beyond, the old factor no
/// longer speaks of the present stiffness.
const LEAST: usize = 20;
const MOST: usize = 200;

/// The last factor made.
#[derive(Default)]
pub(super) struct Reuse {
    factor: Option<Cholesky>,
    /// How much of the mass is in it: it depends on the length of the step in
    /// time, 0 at rest.
    mass: f64,
    /// Rounds that take about half as long as a new factor.
    rounds: usize,
}

/// A symmetric matrix of which the lower half is kept.
pub(super) struct Half<'a>(pub &'a Csr);

impl Operator for Half<'_> {
    fn size(&self) -> usize {
        self.0.nrows
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        y.fill(0.0);
        for r in 0..self.0.nrows {
            let mut own = 0.0;
            for k in self.0.indptr[r]..self.0.indptr[r + 1] {
                let (c, v) = (self.0.indices[k] as usize, self.0.vals[k]);
                own += v * x[c];
                if c != r {
                    y[c] += v * x[r];
                }
            }
            y[r] += own;
        }
    }
}

struct Guide<'a>(&'a Cholesky);

impl Preconditioner for Guide<'_> {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        match self.0.solve(r) {
            Ok(x) => z.copy_from_slice(&x),
            // Ends the iteration: the caller makes a new factor.
            Err(_) => z.fill(f64::NAN),
        }
    }
}

impl Reuse {
    /// Solves `k x = b` with the last factor, `None` when that is not good
    /// enough any more; it is given up then, before a new one takes memory.
    /// `mass`: how much of the mass is in `k`; a factor with another part of
    /// it belongs to a step of another length and is given up as well.
    pub fn solve(
        &mut self,
        k: &Csr,
        mass: f64,
        b: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<Vec<f64>>, SolveError> {
        if (mass - self.mass).abs() > ALIKE * mass.abs() {
            self.factor = None;
        }
        let Some(factor) = &self.factor else {
            return Ok(None);
        };
        match pcg_with(&Half(k), &Guide(factor), b, CLOSE, self.rounds, stopped) {
            Ok(found) => Ok(Some(found.x)),
            Err(SolveError::Stopped) => Err(SolveError::Stopped),
            Err(_) => {
                self.factor = None;
                Ok(None)
            }
        }
    }

    /// `worth`: how many solutions take as long as making the factor.
    pub fn keep(&mut self, factor: Cholesky, mass: f64, worth: usize) {
        self.mass = mass;
        self.rounds = (worth / 2).clamp(LEAST, MOST);
        self.factor = Some(factor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_linsolve::{never, Analysis, Coo};

    /// A chain of springs, held at one end; `soft` gives the stiffness of
    /// the springs in the middle.
    fn chain(size: usize, soft: f64) -> Csr {
        let spring = |i: usize| if (10..20).contains(&i) { soft } else { 1.0 };
        let mut k = Coo::new(size, size);
        for i in 0..size {
            let next = if i + 1 < size { spring(i + 1) } else { 0.0 };
            k.push(i, i, spring(i) + next);
            if i > 0 {
                k.push(i, i - 1, -spring(i));
            }
        }
        k.to_csr()
    }

    fn with(k: &Csr) -> Cholesky {
        Analysis::of(k).unwrap().factor(k, &never).unwrap()
    }

    #[test]
    fn an_old_factor_gives_the_same_correction() {
        let (old, new) = (chain(60, 1.0), chain(60, 0.01));
        let b: Vec<f64> = (0..60).map(|i| (i as f64).sin()).collect();
        let mut reuse = Reuse::default();
        assert!(reuse.solve(&new, 0.0, &b, &never).unwrap().is_none());
        reuse.keep(with(&old), 0.0, 1);
        let found = reuse
            .solve(&new, 0.0, &b, &never)
            .unwrap()
            .expect("near enough");
        let exact = with(&new).solve(&b).unwrap();
        let size = exact.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        for (a, b) in found.iter().zip(&exact) {
            assert!((a - b).abs() < 1e-6 * size, "{a} {b}");
        }
    }

    #[test]
    fn a_factor_that_does_not_help_is_given_up() {
        let b = vec![1.0; 60];
        let mut reuse = Reuse::default();
        reuse.keep(with(&chain(60, 1.0)), 0.0, 1);
        // Not positive: the springs in the middle push.
        assert!(reuse
            .solve(&chain(60, -1.0), 0.0, &b, &never)
            .unwrap()
            .is_none());
        assert!(reuse.factor.is_none());
    }

    #[test]
    fn a_factor_is_kept_as_long_as_it_pays() {
        let mut reuse = Reuse::default();
        for (worth, rounds) in [(1, LEAST), (100, 50), (10_000, MOST)] {
            reuse.keep(with(&chain(60, 1.0)), 0.0, worth);
            assert_eq!(reuse.rounds, rounds);
        }
    }

    #[test]
    fn a_factor_belongs_to_steps_of_one_length() {
        let (k, b) = (chain(60, 1.0), vec![1.0; 60]);
        let mut reuse = Reuse::default();
        reuse.keep(with(&k), 4.0, 1);
        let mut solve = |mass: f64| reuse.solve(&k, mass, &b, &never).unwrap().is_some();
        // The same length up to rounding.
        assert!(solve(4.0 + 1e-15));
        assert!(!solve(5.0));
        // It is gone, not put aside.
        assert!(!solve(4.0));
        reuse.keep(with(&k), 4.0, 1);
        // Back at rest.
        assert!(reuse.solve(&k, 0.0, &b, &never).unwrap().is_none());
    }
}
