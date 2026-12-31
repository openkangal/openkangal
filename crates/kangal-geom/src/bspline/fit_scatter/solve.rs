// SPDX-License-Identifier: AGPL-3.0-or-later
//! The least-squares patch for points with given parameters, with the least
//! bending where they leave it open.

use super::super::query::gauss;
use super::super::space::{basis_at, Cholesky};
use super::super::{BsplineError, KnotSpace};
use glam::{DVec2, DVec3};

/// The integrals of `B_i^(d) B_j^(d)`: per `i` those of `j = i - p ..= i`.
fn gram(space: &KnotSpace, der: usize) -> Vec<Vec<f64>> {
    let (p, n, knots) = (space.degree(), space.count(), space.knots());
    let mut out = vec![vec![0.0; p + 1]; n];
    for span in space.breaks().windows(2) {
        let (first, _) = basis_at(&knots, p, n, 0.5 * (span[0] + span[1]), 0);
        for i in 0..=p {
            for j in 0..=i {
                let f = |t: f64| {
                    let (_, b) = basis_at(&knots, p, n, t, der);
                    b[i] * b[j]
                };
                out[first + i][p + j - i] += gauss(&f, span[0], span[1]);
            }
        }
    }
    out
}

/// The points of the patch over `spaces`, row by row.
pub(super) fn solve(
    spaces: &[KnotSpace; 2],
    points: &[DVec3],
    params: &[DVec2],
    sides: DVec2,
    smooth: f64,
) -> Result<Vec<DVec3>, BsplineError> {
    let [p, q] = [spaces[0].degree(), spaces[1].degree()];
    let [nu, nv] = [spaces[0].count(), spaces[1].count()];
    let knots = [spaces[0].knots(), spaces[1].knots()];
    let count = nu * nv;
    let first: Vec<usize> = (0..count)
        .map(|k| (k / nv).saturating_sub(p) * nv + (k % nv).saturating_sub(q))
        .collect();
    let rows = || -> Vec<Vec<f64>> { (0..count).map(|k| vec![0.0; k + 1 - first[k]]).collect() };
    let mut a = rows();
    let mut b = vec![[0.0; 4]; count];
    let each = 1.0 / points.len().max(1) as f64;
    for (y, t) in points.iter().zip(params) {
        let (iu, bu) = basis_at(&knots[0], p, nu, t.x, 0);
        let (iv, bv) = basis_at(&knots[1], q, nv, t.y, 0);
        for (r, x) in bu.iter().enumerate() {
            for (s, z) in bv.iter().enumerate() {
                let (row, own) = ((iu + r) * nv + iv + s, x * z * each);
                for (c, y) in y.to_array().into_iter().enumerate() {
                    b[row][c] += own * y;
                }
                for (k, x) in bu.iter().enumerate().take(r + 1) {
                    let most = if k == r { s + 1 } else { bv.len() };
                    for (l, z) in bv.iter().enumerate().take(most) {
                        let column = (iu + k) * nv + iv + l;
                        a[row][column - first[row]] += own * x * z;
                    }
                }
            }
        }
    }
    let [gu, gv] = [0, 1].map(|d| [0, 1, 2].map(|der| gram(&spaces[d], der)));
    let (lu, lv) = (sides.x, sides.y);
    let shares = [lv / lu.powi(3), 2.0 / (lu * lv), lu / lv.powi(3)];
    let entry = |g: &[Vec<f64>], i: usize, j: usize, p: usize| {
        let (i, j) = (i.max(j), i.min(j));
        g[i][p + j - i]
    };
    let mut e = rows();
    for (row, own) in e.iter_mut().enumerate() {
        let (i, j) = (row / nv, row % nv);
        for k in i.saturating_sub(p)..=i {
            let last = if k == i { j } else { (j + q).min(nv - 1) };
            for l in j.saturating_sub(q)..=last {
                let sum: f64 = (0..3)
                    .map(|d| shares[d] * entry(&gu[2 - d], i, k, p) * entry(&gv[d], j, l, q))
                    .sum();
                own[k * nv + l - first[row]] = sum;
            }
        }
    }
    let trace = |m: &[Vec<f64>]| m.iter().filter_map(|r| r.last()).sum::<f64>();
    let weight = smooth * trace(&a) / trace(&e).max(f64::MIN_POSITIVE);
    for (a, e) in a.iter_mut().zip(&e) {
        for (a, e) in a.iter_mut().zip(e) {
            *a += weight * e;
        }
    }
    Cholesky::new(first, a)?.solve(&mut b);
    Ok(b.iter().map(|c| DVec3::new(c[0], c[1], c[2])).collect())
}
