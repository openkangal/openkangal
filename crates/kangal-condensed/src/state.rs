// SPDX-License-Identifier: AGPL-3.0-or-later
//! A condensed part as control engineers take it: `x' = A x + B p`,
//! `z = C x + D p`, with `x` its unknowns and their speeds, `p` forces on some
//! of them and `z` the ways, speeds and accelerations of some.

use crate::part::dot;
use crate::{CondenseError, Full};
use kangal_linsolve::{c64, never, DenseCholesky, DenseLu, SolveError};

/// The matrices row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct StateForm {
    /// The number of states: twice the unknowns.
    pub states: usize,
    /// The unknowns that are pushed, and those that are read.
    pub pushed: Vec<usize>,
    pub read: Vec<usize>,
    pub a: Vec<Vec<f64>>,
    pub b: Vec<Vec<f64>>,
    /// The ways of those that are read, then their speeds, then their
    /// accelerations.
    pub c: Vec<Vec<f64>>,
    pub d: Vec<Vec<f64>>,
}

impl StateForm {
    pub fn of(
        stiffness: &Full,
        mass: &Full,
        damping: &Full,
        pushed: &[usize],
        read: &[usize],
    ) -> Result<StateForm, CondenseError> {
        let n = mass.size;
        let fits = stiffness.size == n && damping.size == n;
        if !fits || pushed.iter().chain(read).any(|k| *k >= n) {
            return Err(CondenseError::BadInput("what is pushed or read"));
        }
        let factor = DenseCholesky::factor(mass.values.clone(), n, &never);
        let factor = factor.map_err(|e| match e {
            SolveError::NotPositiveDefinite => {
                CondenseError::BadInput("a mass that is not above zero in every motion")
            }
            other => other.into(),
        })?;
        // `M⁻¹ X`, a column of `X` after the other.
        let over = |of: &dyn Fn(usize, usize) -> f64, columns: usize| -> Vec<f64> {
            let all = (0..columns).flat_map(|c| (0..n).map(move |r| (r, c)));
            let mut out: Vec<f64> = all.map(|(r, c)| of(r, c)).collect();
            factor.solve(&mut out);
            out
        };
        let stiff = over(&|r, c| stiffness.at(r, c), n);
        let slowed = over(&|r, c| damping.at(r, c), n);
        let one = |r: usize, c: usize| f64::from(u8::from(r == pushed[c]));
        let force = over(&one, pushed.len());
        let faster = |r: usize| -> Vec<f64> {
            let own = (0..n).map(|c| -stiff[c * n + r]);
            own.chain((0..n).map(|c| -slowed[c * n + r])).collect()
        };
        let by_force = |r: usize| (0..pushed.len()).map(|c| force[c * n + r]).collect();
        let unit = |k: usize| (0..2 * n).map(|c| f64::from(u8::from(c == k))).collect();
        let nothing = || vec![0.0; pushed.len()];
        let mut out = StateForm {
            states: 2 * n,
            pushed: pushed.to_vec(),
            read: read.to_vec(),
            a: (0..n).map(|r| unit(n + r)).collect(),
            b: (0..n).map(|_| nothing()).collect(),
            c: Vec::with_capacity(3 * read.len()),
            d: Vec::with_capacity(3 * read.len()),
        };
        out.a.extend((0..n).map(faster));
        out.b.extend((0..n).map(by_force));
        for first in [0, n] {
            out.c.extend(read.iter().map(|k| unit(first + k)));
            out.d.extend(read.iter().map(|_| nothing()));
        }
        out.c.extend(read.iter().map(|k| faster(*k)));
        out.d.extend(read.iter().map(|k| by_force(*k)));
        Ok(out)
    }

    /// What is read while force `p` alone swings with the size 1 at `omega`,
    /// in the order of `c`.
    pub fn answer(&self, omega: f64, p: usize) -> Result<Vec<c64>, CondenseError> {
        let n = self.states;
        if p >= self.pushed.len() {
            return Err(CondenseError::BadInput("the force that swings"));
        }
        let at = |k: usize| {
            let (c, r) = (k / n, k % n);
            let turned = if r == c { omega } else { 0.0 };
            c64::new(-self.a[r][c], turned)
        };
        let factor = DenseLu::factor((0..n * n).map(at).collect(), n, &never)?;
        let mut x: Vec<c64> = self.b.iter().map(|row| c64::new(row[p], 0.0)).collect();
        factor.solve(&mut x)?;
        let real: Vec<f64> = x.iter().map(|x| x.re).collect();
        let other: Vec<f64> = x.iter().map(|x| x.im).collect();
        let rows = self.c.iter().zip(&self.d);
        Ok(rows
            .map(|(c, d)| c64::new(dot(c, &real) + d[p], dot(c, &other)))
            .collect())
    }
}
