// SPDX-License-Identifier: AGPL-3.0-or-later
//! Direct sparse Cholesky: the structure of the factor first ([`Analysis`],
//! which knows its size), then the numbers, which can be stopped. Design:
//! `docs/design/simulation-core.md`.

use crate::number::Number;
use crate::ordering::order;
use crate::supernodal::{self, Entries, Lower, Tree};
use crate::{never, Csr, SolveError};
use faer::perm::PermRef;
use faer::sparse::linalg::cholesky::{
    factorize_symbolic_cholesky, CholeskySymbolicParams, SymbolicCholeskyRaw, SymmetricOrdering,
};
use faer::sparse::linalg::SupernodalThreshold;
use faer::sparse::SymbolicSparseColMatRef;
use faer::Side;
use std::sync::Arc;

/// Right sides solved at the same time: more do not get faster.
const TOGETHER: usize = 16;
/// The multiplications of a factorisation that take as long as reading one
/// value of the factor from memory in a solution.
const SOLUTION: usize = 40;

/// The fill-reducing order and the structure of the factor of a matrix. Serves
/// every matrix of the same structure.
pub struct Analysis {
    pub(crate) tree: Arc<Tree>,
    /// Where each unknown stands in the order of elimination; the rows of
    /// the border come last, as they are.
    pub(crate) place: Arc<Vec<usize>>,
}

/// What a matrix answers to a set of forces: see [`Analysis::bordered`].
pub struct Response {
    /// How many forces there are.
    pub count: usize,
    /// `B A⁻¹ Bᵀ`, a full symmetric matrix.
    pub values: Vec<f64>,
}

impl Analysis {
    /// Orders and analyses `a`; only its lower triangle is read. Cannot be
    /// stopped, but takes a small part of the time of the factorisation.
    pub fn of(a: &Csr) -> Result<Analysis, SolveError> {
        Analysis::new(a, None)
    }

    /// The same for `a` with a border: `b`, whose rows have a value for each
    /// unknown. Its factor also gives `B A⁻¹ Bᵀ`, in much less time than one
    /// solution for each row of `b` takes.
    pub fn bordered(a: &Csr, b: &Csr) -> Result<Analysis, SolveError> {
        Analysis::new(a, Some(b))
    }

    fn new(a: &Csr, border: Option<&Csr>) -> Result<Analysis, SolveError> {
        if a.nrows != a.ncols || border.is_some_and(|b| b.ncols != a.nrows) {
            return Err(SolveError::Shape);
        }
        let order = order(a).ok_or(SolveError::TooLarge(usize::MAX))?;
        Analysis::with_order(a, border, order)
    }

    /// The analysis for unknowns eliminated in this `order`.
    pub(crate) fn with_order(
        a: &Csr,
        border: Option<&Csr>,
        mut order: Vec<usize>,
    ) -> Result<Analysis, SolveError> {
        let size = a.nrows + border.map_or(0, |b| b.nrows);
        order.extend(a.nrows..size);
        let mut place = vec![0; size];
        order.iter().enumerate().for_each(|(i, &o)| place[o] = i);

        // The upper triangle by columns, which is the lower one by rows.
        let (mut ptr, mut rows) = (vec![0], Vec::with_capacity(a.nnz() / 2 + size));
        for r in 0..a.nrows {
            let own = a.indices[a.indptr[r]..a.indptr[r + 1]].iter();
            rows.extend(own.map(|c| *c as usize).filter(|c| *c <= r));
            ptr.push(rows.len());
        }
        for r in 0..size - a.nrows {
            let b = border.expect("rows of a border");
            rows.extend(
                b.indices[b.indptr[r]..b.indptr[r + 1]]
                    .iter()
                    .map(|c| *c as usize),
            );
            ptr.push(rows.len());
        }
        let params = CholeskySymbolicParams {
            supernodal_flop_ratio_threshold: SupernodalThreshold::FORCE_SUPERNODAL,
            ..Default::default()
        };
        let symbolic = factorize_symbolic_cholesky(
            SymbolicSparseColMatRef::new_checked(size, size, &ptr, None, &rows),
            Side::Upper,
            SymmetricOrdering::Custom(PermRef::new_checked(&order, &place, size)),
            params,
        );
        let Ok(symbolic) = symbolic else {
            return Err(SolveError::TooLarge(usize::MAX));
        };
        let SymbolicCholeskyRaw::Supernodal(structure) = symbolic.raw() else {
            return Err(SolveError::Shape);
        };
        Ok(Analysis {
            tree: Arc::new(Tree::new(structure, a.nrows)),
            place: Arc::new(place),
        })
    }

    /// The memory of the factor's numbers.
    pub fn bytes(&self) -> usize {
        self.tree
            .values()
            .saturating_mul(std::mem::size_of::<f64>())
    }

    /// About how many solutions take as long as making the factor.
    pub fn worth(&self) -> usize {
        self.tree.work_of_all() / (SOLUTION * self.tree.values()).max(1) + 1
    }

    /// Factorises `a`, which has the structure this analysis was made of.
    pub fn factor(&self, a: &Csr, stopped: &dyn Fn() -> bool) -> Result<Cholesky, SolveError> {
        Ok(self.real(self.numbers(a.into(), None, stopped)?))
    }

    /// Factorises `a` and gives `B A⁻¹ Bᵀ` for the border `b` this analysis
    /// was made of.
    pub fn factor_bordered(
        &self,
        a: &Csr,
        b: &Csr,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(Cholesky, Response), SolveError> {
        if b.nrows != self.place.len() - self.tree.inner || b.ncols != a.nrows {
            return Err(SolveError::Shape);
        }
        let mut factor = self.real(self.numbers(a.into(), Some(b.into()), stopped)?);
        // Elimination leaves `0 - B A⁻¹ Bᵀ` there.
        let mut values = supernodal::remainder(&self.tree, &factor.values);
        values.iter_mut().for_each(|v| *v = -*v);
        factor.values.truncate(self.tree.values_inside());
        factor.values.shrink_to_fit();
        let count = b.nrows;
        Ok((factor, Response { count, values }))
    }

    fn real(&self, values: Vec<f64>) -> Cholesky {
        Cholesky {
            tree: self.tree.clone(),
            place: self.place.clone(),
            values,
        }
    }

    /// The numbers of the factor of `a`, with the `border` this analysis was
    /// made of, if any.
    pub(crate) fn numbers<T: Number>(
        &self,
        a: Entries<T>,
        border: Option<Entries<T>>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<T>, SolveError> {
        let inner = self.tree.inner;
        let rows = border.map_or(0, |b| b.pattern.nrows);
        let fits = a.pattern.nrows == inner && a.pattern.ncols == inner;
        if !fits || self.place.len() != inner + rows {
            return Err(SolveError::Shape);
        }
        if stopped() {
            return Err(SolveError::Stopped);
        }
        let bytes = (self.tree.values()).saturating_mul(std::mem::size_of::<T>());
        // Here for every solver, whether it looks at the size itself or not.
        if bytes > kangal_limits::memory() {
            return Err(SolveError::TooLarge(bytes));
        }
        let mut values: Vec<T> = Vec::new();
        values
            .try_reserve_exact(self.tree.values())
            .map_err(|_| SolveError::TooLarge(bytes))?;
        values.resize(self.tree.values(), T::default());
        let lower = Lower::permuted(a, border, &self.place);
        supernodal::factor(&self.tree, &lower, &mut values, stopped)?;
        crate::made::note(bytes, self.tree.multiplications());
        Ok(values)
    }
}

/// Solves with the factor `values` for several right sides `b` at once.
pub(crate) fn solve_some<T: Number>(
    tree: &Tree,
    place: &[usize],
    values: &[T],
    b: &[&[T]],
    x: &mut [&mut [T]],
) -> Result<(), SolveError> {
    let (n, sides) = (tree.inner, b.len());
    if b.iter().any(|b| b.len() != n) {
        return Err(SolveError::Shape);
    }
    let mut both = vec![T::default(); place.len() * sides];
    for (i, &p) in place[..n].iter().enumerate() {
        for (to, b) in both[p * sides..][..sides].iter_mut().zip(b) {
            *to = b[i];
        }
    }
    supernodal::solve(tree, values, &mut both, sides);
    for (i, &p) in place[..n].iter().enumerate() {
        for (from, x) in both[p * sides..].iter().zip(x.iter_mut()) {
            x[i] = *from;
        }
    }
    Ok(())
}

/// The same for any number of them.
pub(crate) fn solve_together<T: Number>(
    tree: &Tree,
    place: &[usize],
    values: &[T],
    b: &[Vec<T>],
) -> Result<Vec<Vec<T>>, SolveError> {
    let mut out: Vec<Vec<T>> = b.iter().map(|b| vec![T::default(); b.len()]).collect();
    for (b, x) in b.chunks(TOGETHER).zip(out.chunks_mut(TOGETHER)) {
        let b: Vec<&[T]> = b.iter().map(Vec::as_slice).collect();
        let mut x: Vec<&mut [T]> = x.iter_mut().map(Vec::as_mut_slice).collect();
        solve_some(tree, place, values, &b, &mut x)?;
    }
    Ok(out)
}

/// Sparse Cholesky factor of a symmetric positive definite matrix.
pub struct Cholesky {
    tree: Arc<Tree>,
    place: Arc<Vec<usize>>,
    values: Vec<f64>,
}

impl Cholesky {
    /// Factorise. Only the lower triangle of `a` is read, so `a` may hold the
    /// full symmetric matrix or just its lower half.
    pub fn factor(a: &Csr) -> Result<Cholesky, SolveError> {
        Analysis::of(a)?.factor(a, &never)
    }

    /// The number of unknowns.
    pub fn size(&self) -> usize {
        self.tree.inner
    }

    /// Solve `A x = b`.
    pub fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        let mut x = vec![0.0; b.len()];
        solve_some(
            &self.tree,
            &self.place,
            &self.values,
            &[b],
            &mut [x.as_mut_slice()],
        )?;
        Ok(x)
    }

    /// [`Cholesky::solve`] for several right sides in much less time than one
    /// after the other.
    pub fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        solve_together(&self.tree, &self.place, &self.values, b)
    }
}
