// SPDX-License-Identifier: AGPL-3.0-or-later
//! The quadratic error function of dual contouring (Ju et al. 2002): the
//! point closest, in the least-squares sense, to the tangent planes at the
//! surface crossings of a cell's edges.
//!
//! Solved about the mass point (the mean of the crossings) with a
//! truncated eigen decomposition of `AᵀA`: directions whose eigenvalue is
//! small next to the largest are left at the mass point. A flat patch
//! (one normal) gives a point on its plane, an edge (two normals) a point on
//! the crease line, a corner (three) the corner itself. When that point
//! lies outside the cell, [`Qef::solve_in_box`] gives the best point inside
//! it.

use glam::{DMat3, DVec3};

/// Eigenvalues below this fraction of the largest are dropped.
const TRUNCATE: f64 = 0.1;

/// The pull towards the mass point of [`Qef::solve_in_box`], a fraction of
/// the sum of the eigenvalues.
const REGULARISE: f64 = 1e-4;

/// Tangent planes and their mass point.
#[derive(Clone, Copy, Debug, Default)]
pub struct Qef {
    ata: [[f64; 3]; 3],
    atb: DVec3,
    btb: f64,
    mass: DVec3,
    count: f64,
}

impl Qef {
    /// Adds the plane through `p` with unit normal `n`.
    pub fn add(&mut self, p: DVec3, n: DVec3) {
        let a = n.to_array();
        for (i, row) in self.ata.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += a[i] * a[j];
            }
        }
        let d = n.dot(p);
        self.atb += n * d;
        self.btb += d * d;
        self.mass += p;
        self.count += 1.0;
    }

    /// The sum of the squared distances of `x` from the planes.
    pub fn error(&self, x: DVec3) -> f64 {
        let m = DMat3::from_cols_array_2d(&self.ata);
        (x.dot(m * x) - 2.0 * self.atb.dot(x) + self.btb).max(0.0)
    }

    /// The number of planes.
    pub fn count(&self) -> f64 {
        self.count
    }

    pub fn mass_point(&self) -> Option<DVec3> {
        (self.count > 0.0).then(|| self.mass / self.count)
    }

    /// The minimiser, or `None` with no planes or values that are not
    /// finite.
    pub fn solve(&self) -> Option<DVec3> {
        self.solve_truncated(TRUNCATE, 3)
    }

    /// The minimiser kept to at most `rank` directions, the ones whose
    /// eigenvalue is at least `truncate` times the largest; along the
    /// others it stays at the mass point. `rank` 0 is the mass point.
    pub fn solve_truncated(&self, truncate: f64, rank: usize) -> Option<DVec3> {
        let c = self.mass_point()?;
        let m = DMat3::from_cols_array_2d(&self.ata);
        // Solve AᵀA (x − c) = Aᵀb − AᵀA c.
        let rhs = self.atb - m * c;
        let (values, vectors) = eigen(self.ata);
        let top = values.iter().fold(0.0f64, |a, &b| a.max(b.abs()));
        if !(top.is_finite() && top > 0.0) {
            return Some(c);
        }
        let mut order = [0usize, 1, 2];
        order.sort_by(|&i, &j| values[j].abs().total_cmp(&values[i].abs()));
        let mut x = DVec3::ZERO;
        for &k in order.iter().take(rank) {
            if values[k].abs() < truncate * top {
                continue;
            }
            let v = vectors[k];
            x += v * (v.dot(rhs) / values[k]);
        }
        let p = c + x;
        p.is_finite().then_some(p)
    }

    /// The minimiser kept inside the box `[lo, hi]` (a cell).
    ///
    /// A crease through a cell near one of its corners has its points
    /// closest to the mass point outside the cell, so the unconstrained
    /// minimiser leaves it; dropping a direction then puts the vertex on one
    /// side of the crease, off the crease by up to half a cell, and the mesh
    /// saw-tooths along it. The tangent planes still meet inside the cell:
    /// this solves the least-squares problem over the box (every face,
    /// edge and corner of the box as an active set, the feasible point of
    /// least error kept), with a weak pull towards the mass point so that
    /// directions the planes leave free stay at the mass point.
    pub fn solve_in_box(&self, lo: DVec3, hi: DVec3) -> Option<DVec3> {
        let c = self.mass_point()?;
        let m = DMat3::from_cols_array_2d(&self.ata);
        let trace = self.ata[0][0] + self.ata[1][1] + self.ata[2][2];
        if !(trace.is_finite() && trace > 0.0) {
            return None;
        }
        // About the mass point: minimise yᵀHy − 2gᵀy over lo − c ≤ y ≤ hi − c.
        let lambda = REGULARISE * trace;
        let h = m + DMat3::from_diagonal(DVec3::splat(lambda));
        let g = self.atb - m * c;
        let (lo, hi) = (lo - c, hi - c);
        let energy = |y: DVec3| y.dot(h * y) - 2.0 * g.dot(y);
        let slack = 1e-12 * (hi - lo).max_element().max(1e-300);
        let mut best: Option<(f64, DVec3)> = None;
        // Each axis free (0), at its low side (1) or at its high side (2).
        for code in 0..27usize {
            let state = [code % 3, (code / 3) % 3, code / 9];
            let mut y = DVec3::ZERO;
            let mut free = [0usize; 3];
            let mut nf = 0;
            for k in 0..3 {
                match state[k] {
                    0 => {
                        free[nf] = k;
                        nf += 1;
                    }
                    1 => y[k] = lo[k],
                    _ => y[k] = hi[k],
                }
            }
            // H_ff y_f = g_f − H_fx y_x for the free axes.
            let col = |i: usize, j: usize| h.col(j)[i];
            let rhs = |i: usize| {
                let mut r = g[i];
                for k in 0..3 {
                    if state[k] != 0 {
                        r -= col(i, k) * y[k];
                    }
                }
                r
            };
            match nf {
                0 => {}
                1 => {
                    let i = free[0];
                    y[i] = rhs(i) / col(i, i);
                }
                2 => {
                    let (i, j) = (free[0], free[1]);
                    let (a, b, d) = (col(i, i), col(i, j), col(j, j));
                    let det = a * d - b * b;
                    let (ri, rj) = (rhs(i), rhs(j));
                    y[i] = (d * ri - b * rj) / det;
                    y[j] = (a * rj - b * ri) / det;
                }
                _ => {
                    y = h.inverse() * g;
                }
            }
            if !y.is_finite()
                || y.cmplt(lo - DVec3::splat(slack)).any()
                || y.cmpgt(hi + DVec3::splat(slack)).any()
            {
                continue;
            }
            let y = y.clamp(lo, hi);
            let e = energy(y);
            if best.is_none_or(|b| e < b.0) {
                best = Some((e, y));
            }
        }
        best.map(|(_, y)| c + y)
    }

    /// The minimisers that keep the most features, wherever they lie: all
    /// directions down to a nearly flat one (a corner where a wall meets an
    /// edge at a grazing angle), the usual truncation, then two directions.
    pub fn free_candidates(&self) -> impl Iterator<Item = DVec3> + '_ {
        [(1e-4, 3), (TRUNCATE, 3), (TRUNCATE, 2)]
            .into_iter()
            .filter_map(|(truncate, rank)| self.solve_truncated(truncate, rank))
    }

    /// The candidate vertices in the cell `[lo, hi]`, from the most
    /// features kept to the fewest: the [free ones](Qef::free_candidates)
    /// that lie in the cell, the minimiser kept in the cell
    /// ([`Qef::solve_in_box`]), then one direction and the mass point. The
    /// flag says whether the candidate keeps features (is one of the first
    /// two kinds). The mesher takes the first that lies on the surface.
    pub fn candidates(&self, lo: DVec3, hi: DVec3) -> impl Iterator<Item = (DVec3, bool)> + '_ {
        let slack = DVec3::splat(1e-9 * (hi - lo).max_element());
        let in_cell = move |x: &DVec3| x.cmpge(lo - slack).all() && x.cmple(hi + slack).all();
        let boxed = std::iter::once(()).filter_map(move |_| self.solve_in_box(lo, hi));
        let few = [(TRUNCATE, 1), (1.0, 0)]
            .into_iter()
            .filter_map(|(truncate, rank)| self.solve_truncated(truncate, rank))
            .filter(in_cell)
            .map(|x| (x, false));
        self.free_candidates()
            .filter(in_cell)
            .chain(boxed)
            .map(|x| (x, true))
            .chain(few)
            .map(move |(x, features)| (x.clamp(lo, hi), features))
    }
}

/// Eigenvalues and unit eigenvectors of a symmetric 3×3 matrix (cyclic
/// Jacobi rotations).
pub fn eigen(a: [[f64; 3]; 3]) -> ([f64; 3], [DVec3; 3]) {
    let mut a = a;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..24 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs() + 1e-300) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A ← Jᵀ A J with J the rotation in the (p, q) plane.
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let col = |k: usize| DVec3::new(v[0][k], v[1][k], v[2][k]);
    ([a[0][0], a[1][1], a[2][2]], [col(0), col(1), col(2)])
}
