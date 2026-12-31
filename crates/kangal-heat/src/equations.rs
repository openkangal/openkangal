// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the freedoms whose temperature is not given, solved by
//! a factor or, for large models, by conjugate gradients, here or on a
//! graphics card.
//! Design: `docs/design/heat.md`, "Solution".

use crate::error::HeatError;
use crate::krylov;
use crate::pattern::Pattern;
use crate::system::Assembled;
use crate::SolveOptions;
use kangal_linsolve::place::{on_card, Kept};
use kangal_linsolve::{pcg_with, Analysis, Cholesky, Csr, Preconditioner, SolveError};

/// How far the remainder of the iteration falls.
const ITERATED: f64 = 1e-11;
/// With couplings another round follows in any case.
const COUPLED: f64 = 1e-9;

/// What stands beside the matrix: it puts its product with the first into the
/// second, of all freedoms; and how far the remainder falls.
pub(crate) type Beside<'a> = (&'a dyn Fn(&[f64], &mut [f64]), f64);

pub(crate) struct Equations<'o> {
    options: SolveOptions<'o>,
    /// All freedoms, the held ones too.
    whole: usize,
    free: Vec<u32>,
    /// The matrix of the free freedoms, and where its values come from.
    matrix: Csr,
    from: Vec<u32>,
    /// The structure of the factor; `None`: iterate.
    analysis: Option<Analysis>,
    /// The factor of the values now in `matrix`.
    factor: Option<Cholesky>,
    /// The same values prepared for a card, once they were iterated with.
    kept: Option<Kept>,
}

impl<'o> Equations<'o> {
    pub fn new(
        pattern: &Pattern,
        held: &[Option<u32>],
        options: &SolveOptions<'o>,
    ) -> Result<Equations<'o>, HeatError> {
        let mut number = vec![u32::MAX; pattern.size()];
        let mut free = Vec::new();
        for (i, h) in held.iter().enumerate() {
            if h.is_none() {
                number[i] = free.len() as u32;
                free.push(i as u32);
            }
        }
        let mut matrix = Csr {
            nrows: free.len(),
            ncols: free.len(),
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        let mut from = Vec::new();
        for &i in &free {
            for k in pattern.starts[i as usize]..pattern.starts[i as usize + 1] {
                let column = number[pattern.columns[k] as usize];
                if column != u32::MAX {
                    matrix.indices.push(column);
                    from.push(k as u32);
                }
            }
            matrix.indptr.push(matrix.indices.len());
        }
        matrix.vals = vec![0.0; from.len()];
        let direct = !free.is_empty() && free.len() <= options.direct_nodes;
        let analysis = match direct {
            true => Some(Analysis::of(&matrix)?),
            false => None,
        };
        Ok(Equations {
            options: *options,
            whole: pattern.size(),
            free,
            matrix,
            from,
            analysis,
            factor: None,
            kept: None,
        })
    }

    /// The changes of all freedoms that `heat` makes with the matrix and the
    /// couplings of `all`; zero where the temperature is given.
    pub fn solve(&mut self, all: &Assembled, heat: &[f64]) -> Result<Vec<f64>, HeatError> {
        // Held freedoms change nothing and are not asked.
        let times = |x: &[f64], y: &mut [f64]| {
            y.fill(0.0);
            all.couplings.iter().for_each(|c| c.take(x, y));
        };
        let more: Option<Beside> = (!all.couplings.is_empty()).then_some((&times, COUPLED));
        self.solve_with(&all.matrix, more, heat)
    }

    /// The same with a `matrix` alone, and with something `beside` it that
    /// need not be symmetric.
    pub fn solve_with(
        &mut self,
        matrix: &[f64],
        beside: Option<Beside>,
        heat: &[f64],
    ) -> Result<Vec<f64>, HeatError> {
        let mut out = vec![0.0; heat.len()];
        if self.free.is_empty() {
            return Ok(out);
        }
        self.take(matrix);
        let right: Vec<f64> = self.free.iter().map(|i| heat[*i as usize]).collect();
        if self.factor.is_none() {
            if let Some(analysis) = &self.analysis {
                match analysis.factor(&self.matrix, self.options.stopped) {
                    Ok(f) => self.factor = Some(f),
                    // The iteration needs hardly any memory.
                    Err(SolveError::TooLarge(_)) => self.analysis = None,
                    Err(e) => return Err(e.into()),
                }
            }
        }
        let found = match (beside, &self.factor) {
            (Some(more), _) => self.coupled(more, &right)?,
            (None, Some(factor)) => factor.solve(&right)?,
            (None, None) => self.iterate(&right)?,
        };
        for (i, x) in self.free.iter().zip(found) {
            out[*i as usize] = x;
        }
        Ok(out)
    }

    /// Takes over the values; the factor stays when they are the same.
    fn take(&mut self, all: &[f64]) {
        let mut same = true;
        for (v, k) in self.matrix.vals.iter_mut().zip(&self.from) {
            let new = all[*k as usize];
            same &= *v == new;
            *v = new;
        }
        if !same {
            self.factor = None;
            self.kept = None;
        }
    }

    /// With more beside the matrix, which is what it is iterated with.
    fn coupled(&self, (more, left): Beside, right: &[f64]) -> Result<Vec<f64>, SolveError> {
        let size = self.whole;
        let times = |x: &[f64], y: &mut [f64]| {
            self.matrix.matvec(x, y);
            let (mut whole, mut out) = (vec![0.0; size], vec![0.0; size]);
            for (i, x) in self.free.iter().zip(x) {
                whole[*i as usize] = *x;
            }
            more(&whole, &mut out);
            for (y, i) in y.iter_mut().zip(&self.free) {
                *y += out[*i as usize];
            }
        };
        let most = 200 + 2 * self.free.len();
        let stopped = self.options.stopped;
        match &self.factor {
            Some(f) => krylov::solve(times, &Factored(f), right, left, most, stopped),
            None => {
                let sweep = Sweep::of(&self.matrix)?;
                krylov::solve(times, &sweep, right, left, most, stopped)
            }
        }
    }

    fn iterate(&mut self, right: &[f64]) -> Result<Vec<f64>, SolveError> {
        let most = 200 + 2 * self.free.len();
        let stopped = self.options.stopped;
        let matrix = &self.matrix;
        let kept = match &mut self.kept {
            Some(kept) => kept,
            none => none.insert(Kept::of_single(matrix, stopped)?),
        };
        on_card(kept, matrix, right, ITERATED, stopped, || {
            let sweep = Sweep::of(matrix)?;
            pcg_with(matrix, &sweep, right, ITERATED, most, stopped)
        })
    }
}

/// A factor as the start of an iteration.
struct Factored<'a>(&'a Cholesky);

impl Preconditioner for Factored<'_> {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        match self.0.solve(r) {
            Ok(x) => z.copy_from_slice(&x),
            // Only a wrong length fails; the iteration then says so.
            Err(_) => z.fill(f64::NAN),
        }
    }
}

/// One sweep of Gauss and Seidel down the equations and one back.
struct Sweep<'a> {
    matrix: &'a Csr,
    /// Where the entries of the diagonal are.
    diagonal: Vec<usize>,
}

impl<'a> Sweep<'a> {
    fn of(matrix: &'a Csr) -> Result<Sweep<'a>, SolveError> {
        let place = |i| {
            let k = matrix.position(i, i)?;
            (matrix.vals[k] > 0.0).then_some(k)
        };
        let diagonal: Option<Vec<usize>> = (0..matrix.nrows).map(place).collect();
        Ok(Sweep {
            matrix,
            diagonal: diagonal.ok_or(SolveError::BadDiagonal)?,
        })
    }
}

impl Preconditioner for Sweep<'_> {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        let a = self.matrix;
        let rest = |entries: std::ops::Range<usize>, z: &[f64]| -> f64 {
            let columns = &a.indices[entries.clone()];
            let pairs = columns.iter().zip(&a.vals[entries]);
            pairs.map(|(c, v)| v * z[*c as usize]).sum()
        };
        for (i, &d) in self.diagonal.iter().enumerate() {
            z[i] = (r[i] - rest(a.indptr[i]..d, z)) / a.vals[d];
        }
        for (i, &d) in self.diagonal.iter().enumerate().rev() {
            z[i] -= rest(d + 1..a.indptr[i + 1], z) / a.vals[d];
        }
    }
}
