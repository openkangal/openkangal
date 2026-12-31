// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dense Householder QR with column pivoting, the only factorisation the solver
//! needs (docs/design/solver.md §7).
//!
//! The solver factorises the **transposed** Jacobian `A = Jᵀ` (unknowns × equations).
//! Column pivoting on `A` orders the equations by how much new information each
//! brings, so one factorisation gives:
//! - the numerical rank (how many equations are independent),
//! - which equations are independent (the first `rank` pivots),
//! - the minimum-norm solution of `J Δ = b` over those equations,
//! - which unknowns are determined (no component in the null space of `J`).

/// `A · P = Q · R` for a dense `rows × cols` matrix `A`.
#[derive(Clone, Debug)]
pub struct Qrcp {
    rows: usize,
    /// Number of independent columns found.
    pub rank: usize,
    /// `perm[k]` is the original index of the k-th pivot column.
    pub perm: Vec<usize>,
    /// Householder vectors, one per pivot step, each of length `rows - k`.
    reflectors: Vec<Vec<f64>>,
    /// The upper triangle `R[i][j]` for `i <= j < rank`, row-major `rank × rank`.
    r: Vec<f64>,
    /// The first `rank` rows of the dependent columns (`R₁₂`), one vector of
    /// length `rank` per dependent column, in pivot order.
    r12: Vec<Vec<f64>>,
}

/// Columns whose remaining norm falls below `tolerance · largest initial
/// column norm` count as dependent.
pub const RANK_TOLERANCE: f64 = 1e-10;

impl Qrcp {
    /// Factorises the matrix given as its columns (`cols[j]` has `rows` entries).
    pub fn new(rows: usize, cols: &[Vec<f64>]) -> Qrcp {
        Qrcp::with_tolerance(rows, cols, RANK_TOLERANCE)
    }

    /// [`Qrcp::new`] with another relative rank tolerance (a Jacobian made
    /// by finite differences, rigid.rs).
    pub fn with_tolerance(rows: usize, cols: &[Vec<f64>], tolerance: f64) -> Qrcp {
        let n = cols.len();
        let mut a: Vec<Vec<f64>> = cols.to_vec();
        debug_assert!(a.iter().all(|c| c.len() == rows));
        let mut perm: Vec<usize> = (0..n).collect();
        let scale = a
            .iter()
            .map(|c| norm(c))
            .filter(|v| v.is_finite())
            .fold(0.0f64, f64::max)
            .max(f64::MIN_POSITIVE);
        let tol = tolerance * scale;
        let mut reflectors = Vec::new();
        let mut diag = Vec::new();
        let steps = rows.min(n);
        let mut rank = 0;
        // Squared norms of the columns below the current row, downdated after
        // each step and recomputed when cancellation makes them unreliable.
        // A column with a NaN or an infinite entry never becomes a pivot (a
        // NaN norm loses every comparison, so it would stay where it is and
        // be taken): it counts as dependent, with a norm below every other.
        // So does one whose squares overflow: its norm would divide by itself
        // to a NaN.
        let finite: Vec<bool> = a.iter().map(|c| c.iter().all(|v| v.is_finite())).collect();
        let mut norms: Vec<f64> = a
            .iter()
            .zip(&finite)
            .map(|(c, &ok)| {
                let square: f64 = c.iter().map(|v| v * v).sum();
                if ok && square.is_finite() {
                    square
                } else {
                    -1.0
                }
            })
            .collect();
        let mut exact = norms.clone();
        for k in 0..steps {
            // Pivot: the column with the largest norm below row k.
            let mut best = k;
            for j in k..n {
                if norms[j] > norms[best] {
                    best = j;
                }
            }
            if norms[best] < 0.0 {
                break;
            }
            let best_norm = norm(&a[best][k..]);
            // A norm that is no number stops too.
            if !best_norm.is_finite() || best_norm <= tol {
                break;
            }
            a.swap(k, best);
            perm.swap(k, best);
            norms.swap(k, best);
            exact.swap(k, best);
            // Householder vector for a[k][k..].
            let x = &a[k][k..];
            let alpha = if x[0] >= 0.0 { -best_norm } else { best_norm };
            let mut v: Vec<f64> = x.to_vec();
            v[0] -= alpha;
            let vn = norm(&v);
            if vn > 0.0 {
                v.iter_mut().for_each(|e| *e /= vn);
            }
            for col in a.iter_mut().skip(k) {
                reflect(&v, &mut col[k..]);
            }
            for j in k + 1..n {
                if norms[j] < 0.0 {
                    continue;
                }
                norms[j] -= a[j][k] * a[j][k];
                if norms[j] <= 1e-8 * exact[j] {
                    norms[j] = a[j][k + 1..].iter().map(|v| v * v).sum();
                    exact[j] = norms[j];
                }
            }
            diag.push(alpha);
            reflectors.push(v);
            rank = k + 1;
        }
        let mut r = vec![0.0; rank * rank];
        for i in 0..rank {
            for j in i..rank {
                r[i * rank + j] = a[j][i];
            }
            r[i * rank + i] = diag[i];
        }
        let r12 = a[rank..].iter().map(|col| col[..rank].to_vec()).collect();
        Qrcp {
            rows,
            rank,
            perm,
            reflectors,
            r,
            r12,
        }
    }

    /// `R[i][j]` for `i <= j < rank`.
    pub fn r(&self, i: usize, j: usize) -> f64 {
        self.r[i * self.rank + j]
    }

    /// `Q · y` where `y` has `rows` entries.
    pub fn apply_q(&self, y: &mut [f64]) {
        for (k, v) in self.reflectors.iter().enumerate().rev() {
            reflect(v, &mut y[k..]);
        }
    }

    /// `Qᵀ · y` where `y` has `rows` entries.
    pub fn apply_qt(&self, y: &mut [f64]) {
        for (k, v) in self.reflectors.iter().enumerate() {
            reflect(v, &mut y[k..]);
        }
    }

    /// The factors of the independent columns whose sum comes nearest to `y`
    /// (by original column, 0 for the dependent ones), and what of `y` no sum
    /// of columns gives.
    pub fn nearest(&self, y: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let mut c = y.to_vec();
        self.apply_qt(&mut c);
        let mut rest = vec![0.0; self.rows];
        rest[self.rank..].copy_from_slice(&c[self.rank..]);
        self.apply_q(&mut rest);
        for i in (0..self.rank).rev() {
            let s: f64 = (i + 1..self.rank).map(|k| self.r(i, k) * c[k]).sum();
            c[i] = (c[i] - s) / self.r(i, i);
        }
        let mut out = vec![0.0; self.perm.len()];
        for (i, own) in self.perm.iter().enumerate().take(self.rank) {
            out[*own] = c[i];
        }
        (out, rest)
    }

    /// Unit vectors square to every column and to each other.
    pub fn complement(&self) -> Vec<Vec<f64>> {
        let one = |k: usize| {
            let mut e = vec![0.0; self.rows];
            e[k] = 1.0;
            self.apply_q(&mut e);
            e
        };
        (self.rank..self.rows).map(one).collect()
    }

    /// With `A = Jᵀ`: the minimum-norm `Δ` (length `rows`) that satisfies the
    /// independent equations of `J Δ = b` (`b` indexed by original column). The
    /// equations found dependent are left out; for consistent systems they hold
    /// anyway.
    pub fn min_norm_solve(&self, b: &[f64]) -> Vec<f64> {
        // (A P)ᵀ = Pᵀ J = Rᵀ Qᵀ, so R₁₁ᵀ y₁ = (Pᵀ b)[..rank] and Δ = Q [y₁; 0].
        let mut y = vec![0.0; self.rows];
        for i in 0..self.rank {
            let mut s = b[self.perm[i]];
            for (k, yk) in y.iter().enumerate().take(i) {
                s -= self.r(k, i) * yk;
            }
            y[i] = s / self.r(i, i);
        }
        self.apply_q(&mut y);
        y
    }

    /// For every dependent column: the original indices of the columns that
    /// take part in its linear dependency (itself and the independent columns
    /// with non-zero coefficients). A column is redundant — removing it keeps
    /// the rank — exactly when it appears in one of these.
    pub fn dependencies(&self) -> Vec<Vec<usize>> {
        let columns = |v: Vec<(usize, f64)>| v.into_iter().map(|(i, _)| i).collect();
        self.null_vectors().into_iter().map(columns).collect()
    }

    /// The dependencies with their factors: for each dependent column a sum
    /// of columns that is nought, itself first with the factor 1.
    pub fn null_vectors(&self) -> Vec<Vec<(usize, f64)>> {
        let mut out = Vec::new();
        for (j, rhs) in self.r12.iter().enumerate() {
            // R₁₁ c = rhs, upper triangular.
            let mut c = rhs.clone();
            for i in (0..self.rank).rev() {
                let s: f64 = (i + 1..self.rank).map(|k| self.r(i, k) * c[k]).sum();
                c[i] = (c[i] - s) / self.r(i, i);
            }
            let scale = c.iter().fold(1.0f64, |m, v| m.max(v.abs()));
            let mut group = vec![(self.perm[self.rank + j], 1.0)];
            group.extend(
                c.iter()
                    .enumerate()
                    .filter(|(_, v)| v.abs() > 1e-9 * scale)
                    .map(|(i, v)| (self.perm[i], -v)),
            );
            out.push(group);
        }
        out
    }

    /// For each row of `A` (each unknown when `A = Jᵀ`): the squared length of
    /// its projection onto the range of `A`. 1 means the unknown is fully
    /// determined by the equations, 0 means they say nothing about it.
    pub fn row_coverage(&self) -> Vec<f64> {
        let mut cover = vec![0.0; self.rows];
        for k in 0..self.rank {
            let mut e = vec![0.0; self.rows];
            e[k] = 1.0;
            self.apply_q(&mut e);
            for (c, q) in cover.iter_mut().zip(&e) {
                *c += q * q;
            }
        }
        cover
    }
}

fn norm(x: &[f64]) -> f64 {
    x.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// `x ← (I − 2 v vᵀ) x` for a unit vector `v`.
fn reflect(v: &[f64], x: &mut [f64]) {
    let d: f64 = v.iter().zip(x.iter()).map(|(a, b)| a * b).sum();
    for (xi, vi) in x.iter_mut().zip(v) {
        *xi -= 2.0 * d * vi;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `J` given by rows (equations); returns its columns as `Jᵀ`'s columns.
    fn transposed(j: &[&[f64]]) -> (usize, Vec<Vec<f64>>) {
        let n = j[0].len();
        (n, j.iter().map(|row| row.to_vec()).collect())
    }

    fn mul(j: &[&[f64]], x: &[f64]) -> Vec<f64> {
        j.iter()
            .map(|row| row.iter().zip(x).map(|(a, b)| a * b).sum())
            .collect()
    }

    /// A column with a NaN or an infinity (an equation whose gradient is not
    /// a number) never becomes a pivot; it counts as dependent and leaves the
    /// factorisation of the others finite. NaN loses every comparison,
    /// `best_norm <= tol` too, so a plain search would keep it as the pivot.
    #[test]
    fn a_column_that_is_not_finite_is_never_a_pivot() {
        for bad in [f64::NAN, f64::INFINITY, 1e200] {
            let cols = vec![
                vec![bad, 0.0, 0.0],
                vec![2.0, 1.0, 0.0],
                vec![0.0, 1.0, 4.0],
            ];
            let q = Qrcp::new(3, &cols);
            assert_eq!(q.rank, 2, "{bad}");
            assert!(!q.perm[..q.rank].contains(&0), "{bad}: {:?}", q.perm);
            // Equations 1 and 2 hold; 0 is left out.
            let x = q.min_norm_solve(&[123.0, 1.0, 2.0]);
            assert!(x.iter().all(|v| v.is_finite()), "{x:?}");
            let j: &[&[f64]] = &[&[2.0, 1.0, 0.0], &[0.0, 1.0, 4.0]];
            for (got, want) in mul(j, &x).iter().zip([1.0, 2.0]) {
                assert!((got - want).abs() < 1e-12);
            }
            assert!(q.row_coverage().iter().all(|c| c.is_finite()));
            // Only non-finite columns: rank 0, nothing taken.
            assert_eq!(Qrcp::new(2, &[vec![bad, 1.0], vec![1.0, bad]]).rank, 0);
        }
    }

    #[test]
    fn square_full_rank_system_is_solved_exactly() {
        let j: &[&[f64]] = &[&[2.0, 1.0, 0.0], &[1.0, 3.0, 1.0], &[0.0, 1.0, 4.0]];
        let (n, cols) = transposed(j);
        let q = Qrcp::new(n, &cols);
        assert_eq!(q.rank, 3);
        let b = [1.0, 2.0, 3.0];
        let x = q.min_norm_solve(&b);
        for (got, want) in mul(j, &x).iter().zip(b) {
            assert!((got - want).abs() < 1e-12);
        }
        assert!(q.row_coverage().iter().all(|c| (c - 1.0).abs() < 1e-12));
    }

    #[test]
    fn underdetermined_system_gets_the_minimum_norm_solution() {
        // One equation x + y = 2 in (x, y, z): minimum norm is (1, 1, 0).
        let j: &[&[f64]] = &[&[1.0, 1.0, 0.0]];
        let (n, cols) = transposed(j);
        let q = Qrcp::new(n, &cols);
        assert_eq!(q.rank, 1);
        let x = q.min_norm_solve(&[2.0]);
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 1.0).abs() < 1e-12);
        assert!(x[2].abs() < 1e-12);
        // x and y are half covered, z not at all.
        let c = q.row_coverage();
        assert!((c[0] - 0.5).abs() < 1e-12 && (c[1] - 0.5).abs() < 1e-12 && c[2].abs() < 1e-12);
    }

    #[test]
    fn dependent_equations_lower_the_rank_and_are_left_out() {
        // Row 3 = row 1 + row 2.
        let j: &[&[f64]] = &[&[1.0, 0.0], &[0.0, 1.0], &[1.0, 1.0]];
        let (n, cols) = transposed(j);
        let q = Qrcp::new(n, &cols);
        assert_eq!(q.rank, 2);
        // Consistent right-hand side: the dropped equation holds as well.
        let x = q.min_norm_solve(&[1.0, 2.0, 3.0]);
        for (got, want) in mul(j, &x).iter().zip([1.0, 2.0, 3.0]) {
            assert!((got - want).abs() < 1e-12);
        }
    }

    #[test]
    fn dependencies_name_the_columns_involved() {
        // e2 = e0 + e1; e3 is independent of everything.
        let j: &[&[f64]] = &[
            &[1.0, 0.0, 0.0],
            &[0.0, 1.0, 0.0],
            &[1.0, 1.0, 0.0],
            &[0.0, 0.0, 1.0],
        ];
        let (n, cols) = transposed(j);
        let q = Qrcp::new(n, &cols);
        let deps = q.dependencies();
        assert_eq!(deps.len(), 1);
        let mut group = deps[0].clone();
        group.sort();
        assert_eq!(group, vec![0, 1, 2]);
    }

    #[test]
    fn small_columns_are_pivoted_last() {
        // A weak equation (weight 1e-3) that conflicts with a strong one is the
        // one left out: this is how drag equations yield to constraints.
        let j: &[&[f64]] = &[&[1e-3, 0.0], &[1.0, 0.0], &[0.0, 1.0]];
        let (n, cols) = transposed(j);
        let q = Qrcp::new(n, &cols);
        assert_eq!(q.rank, 2);
        assert_eq!(q.perm[2], 0, "the weak equation is the dependent one");
        let x = q.min_norm_solve(&[5e-3, 1.0, 1.0]);
        assert!((x[0] - 1.0).abs() < 1e-12, "the strong equation wins");
    }

    #[test]
    fn the_nearest_sum_of_columns_and_what_is_square_to_them() {
        // (1, 1, 0) and (0, 1, 0), the first twice; z is reached by none.
        let cols = [
            vec![1.0, 1.0, 0.0],
            vec![0.0, 1.0, 0.0],
            vec![1.0, 1.0, 0.0],
        ];
        let q = Qrcp::new(3, &cols);
        let (factors, rest) = q.nearest(&[2.0, 5.0, 7.0]);
        let sum = |k: usize| -> f64 { cols.iter().zip(&factors).map(|(c, f)| c[k] * f).sum() };
        assert!((sum(0) - 2.0).abs() < 1e-12 && (sum(1) - 5.0).abs() < 1e-12);
        assert!((rest[2] - 7.0).abs() < 1e-12 && rest[0].hypot(rest[1]) < 1e-12);
        let free = q.complement();
        assert_eq!(free.len(), 1);
        assert!((free[0][2].abs() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn zero_matrix_has_rank_zero() {
        let q = Qrcp::new(3, &[vec![0.0; 3], vec![0.0; 3]]);
        assert_eq!(q.rank, 0);
        assert_eq!(q.min_norm_solve(&[1.0, 1.0]), vec![0.0; 3]);
        assert!(q.row_coverage().iter().all(|c| *c == 0.0));
    }

    #[test]
    fn random_systems_match_their_right_hand_side() {
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
        };
        for (m, n) in [(3, 5), (5, 5), (8, 20), (1, 4), (12, 12)] {
            let rows: Vec<Vec<f64>> = (0..m).map(|_| (0..n).map(|_| rnd()).collect()).collect();
            let refs: Vec<&[f64]> = rows.iter().map(|r| r.as_slice()).collect();
            let (nn, cols) = transposed(&refs);
            let q = Qrcp::new(nn, &cols);
            assert_eq!(q.rank, m.min(n));
            let b: Vec<f64> = (0..m).map(|_| rnd()).collect();
            let x = q.min_norm_solve(&b);
            for (got, want) in mul(&refs, &x).iter().zip(&b) {
                assert!((got - want).abs() < 1e-9, "{m}x{n}");
            }
        }
    }
}
