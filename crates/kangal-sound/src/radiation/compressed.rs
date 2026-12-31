// SPDX-License-Identifier: AGPL-3.0-or-later
//! The integral equation of a large skin. The full matrix grows with the
//! square of the number of pieces; most of it is what groups do to groups far
//! away, a short sum each. What is left is solved step by step (GMRES: Y.
//! Saad and M. H. Schultz, SIAM J. Sci. Stat. Comput. 7 (1986) 856), helped
//! by the exact solution for each small group alone. Design:
//! `docs/design/sound.md`, "Large skins".

use super::cluster::{Pair, Tree};
use super::low_rank::LowRank;
use super::Skin;
use crate::SoundError;
use kangal_linsolve::{c64, in_parallel, DenseLu, SolveError};
use std::sync::Mutex;

/// The error of each short sum, and what may be left of the equations.
const SUMS: f64 = 1e-5;
const LEFT: f64 = 1e-5;
/// Steps after which it is given up; a few dozen are usual.
const STEPS: usize = 300;
/// Pairs worked on between two questions whether to stop.
const BATCH: usize = 512;

/// One pair of groups in one of the two matrices.
enum Part {
    /// By rows.
    Full(Vec<c64>),
    Sum(LowRank),
}

impl Part {
    fn add_product(&self, x: &[c64], y: &mut [c64]) {
        match self {
            Part::Sum(s) => s.add_product(x, y),
            Part::Full(all) => {
                for (y, row) in y.iter_mut().zip(all.chunks_exact(x.len())) {
                    row.iter().zip(x).for_each(|(a, x)| *y += *a * *x);
                }
            }
        }
    }
}

/// The two sides of the equation for a pair: what a pressure and what a
/// velocity of the second group does at the first one.
struct Block {
    pair: Pair,
    sides: [Part; 2],
}

struct Matrix<'t> {
    tree: &'t Tree,
    blocks: Vec<Block>,
}

/// Solves for each of `velocities`. `entry(i, j)` gives the factors of the
/// pressure and of the velocity of piece `j` in the equation of piece `i`.
pub(super) fn solve(
    skin: &Skin,
    entry: &(dyn Fn(usize, usize) -> [c64; 2] + Sync),
    velocities: &[Vec<c64>],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Vec<c64>>, SoundError> {
    let tree = Tree::of(skin);
    let matrix = Matrix::of(skin, &tree, entry, stopped)?;
    let alone = matrix.alone()?;
    let mut out = Vec::with_capacity(velocities.len());
    for v in velocities {
        let sorted: Vec<c64> = tree.order.iter().map(|i| v[*i]).collect();
        let right = matrix.product(1, &sorted);
        let found = gmres(&matrix, &alone, right, stopped)?;
        let mut p = vec![c64::default(); found.len()];
        tree.order.iter().zip(found).for_each(|(i, f)| p[*i] = f);
        out.push(p);
    }
    Ok(out)
}

impl<'t> Matrix<'t> {
    fn of(
        skin: &Skin,
        tree: &'t Tree,
        entry: &(dyn Fn(usize, usize) -> [c64; 2] + Sync),
        stopped: &dyn Fn() -> bool,
    ) -> Result<Matrix<'t>, SoundError> {
        let pairs = tree.pairs(skin);
        let one = |pair: &Pair| -> Block {
            let (to, from) = (&tree.clusters[pair.to].own, &tree.clusters[pair.from].own);
            let at =
                |i: usize, j: usize| entry(tree.order[to.start + i], tree.order[from.start + j]);
            let size = [to.len(), from.len()];
            let sum = |side: usize| {
                let own = || LowRank::of(size, SUMS, |i, j| at(i, j)[side]);
                pair.is_far.then(own).flatten().map(Part::Sum)
            };
            let sides = match [sum(0), sum(1)] {
                [Some(a), Some(b)] => [a, b],
                sums => {
                    let mut full = [0, 1].map(|_| Vec::with_capacity(size[0] * size[1]));
                    for i in 0..size[0] {
                        for j in 0..size[1] {
                            let both = at(i, j);
                            full.iter_mut().zip(both).for_each(|(f, v)| f.push(v));
                        }
                    }
                    let [a, b] = full.map(Part::Full);
                    let [first, second] = sums;
                    [first.unwrap_or(a), second.unwrap_or(b)]
                }
            };
            Block { pair: *pair, sides }
        };
        let mut blocks = Vec::with_capacity(pairs.len());
        for some in pairs.chunks(BATCH) {
            if stopped() {
                return Err(SoundError::Stopped);
            }
            blocks.extend(super::equation::map(some.len(), |i| one(&some[i])));
        }
        Ok(Matrix { tree, blocks })
    }

    /// The product of one side with `x`, both in the order of the tree.
    fn product(&self, side: usize, x: &[c64]) -> Vec<c64> {
        let whole = Mutex::new(vec![c64::default(); x.len()]);
        let clusters = &self.tree.clusters;
        in_parallel(self.blocks.chunks(BATCH).collect(), |blocks: &[Block]| {
            let mut own = vec![c64::default(); x.len()];
            for b in blocks {
                let (to, from) = (&clusters[b.pair.to].own, &clusters[b.pair.from].own);
                b.sides[side].add_product(&x[from.clone()], &mut own[to.clone()]);
            }
            let mut whole = whole.lock().expect("no block panics");
            whole.iter_mut().zip(own).for_each(|(w, o)| *w += o);
        });
        whole.into_inner().expect("no block panics")
    }

    /// The equations of each smallest group alone, solved.
    fn alone(&self) -> Result<Vec<(usize, DenseLu)>, SoundError> {
        let mut out = Vec::new();
        for b in self.blocks.iter().filter(|b| b.pair.to == b.pair.from) {
            let own = &self.tree.clusters[b.pair.to];
            debug_assert!(own.is_leaf());
            let Part::Full(rows) = &b.sides[0] else {
                continue;
            };
            let n = own.own.len();
            let columns = (0..n * n).map(|k| rows[(k % n) * n + k / n]).collect();
            let factor = DenseLu::factor(columns, n, &kangal_linsolve::never)?;
            out.push((own.own.start, factor));
        }
        out.sort_by_key(|a| a.0);
        Ok(out)
    }
}

fn helped(alone: &[(usize, DenseLu)], x: &mut [c64]) -> Result<(), SoundError> {
    let mut rest = x;
    let ends = alone.iter().skip(1).map(|a| a.0);
    let sizes: Vec<usize> = (alone.iter().zip(ends).map(|(a, end)| end - a.0)).collect();
    for (k, (_, factor)) in alone.iter().enumerate() {
        let size = sizes.get(k).copied().unwrap_or(rest.len());
        let (own, others) = rest.split_at_mut(size);
        factor.solve(own)?;
        rest = others;
    }
    Ok(())
}

fn size(v: &[c64]) -> f64 {
    v.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

fn gmres(
    matrix: &Matrix,
    alone: &[(usize, DenseLu)],
    right: Vec<c64>,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<c64>, SoundError> {
    let whole = size(&right);
    if whole == 0.0 {
        return Ok(right);
    }
    let mut basis = vec![right.iter().map(|v| *v / whole).collect::<Vec<c64>>()];
    // The triangle the rotations leave, by columns, and the turned right side.
    let mut columns: Vec<Vec<c64>> = Vec::new();
    let mut turns: Vec<(f64, c64)> = Vec::new();
    let mut side = vec![c64::new(whole, 0.0)];
    loop {
        let k = columns.len();
        let left = side[k].norm() / whole;
        if left <= LEFT {
            break;
        }
        if k == STEPS || !left.is_finite() {
            return Err(SolveError::NoConvergence(left).into());
        }
        if stopped() {
            return Err(SoundError::Stopped);
        }
        let mut w = basis[k].clone();
        helped(alone, &mut w)?;
        let mut w = matrix.product(0, &w);
        let mut column = Vec::with_capacity(k + 2);
        for v in &basis {
            let each = v.iter().zip(&w).map(|(v, w)| v.conj() * *w);
            let part = each.fold(c64::default(), |sum, p| sum + p);
            w.iter_mut().zip(v).for_each(|(w, v)| *w -= part * *v);
            column.push(part);
        }
        let next = size(&w);
        for (i, (c, s)) in turns.iter().enumerate() {
            let (a, b) = (column[i], column[i + 1]);
            column[i] = a * *c + *s * b;
            column[i + 1] = b * *c - s.conj() * a;
        }
        // The next length turned into the diagonal.
        let a = column[k];
        let long = a.norm().hypot(next);
        if !(long > 0.0) {
            return Err(SolveError::NoConvergence(left).into());
        }
        let (c, s) = if a.norm() > 0.0 {
            (a.norm() / long, a / a.norm() * (next / long))
        } else {
            (0.0, c64::new(1.0, 0.0))
        };
        column[k] = a * c + s * next;
        columns.push(column);
        turns.push((c, s));
        let own = side[k];
        side[k] = own * c;
        side.push(-(s.conj() * own));
        if next > 0.0 {
            basis.push(w.into_iter().map(|v| v / next).collect());
        } else {
            break;
        }
    }
    let k = columns.len();
    let mut y = side[..k].to_vec();
    for i in (0..k).rev() {
        for j in i + 1..k {
            let by = columns[j][i] * y[j];
            y[i] -= by;
        }
        y[i] /= columns[i][i];
    }
    let mut x = vec![c64::default(); right.len()];
    for (v, y) in basis.iter().zip(&y) {
        x.iter_mut().zip(v).for_each(|(x, v)| *x += *v * *y);
    }
    helped(alone, &mut x)?;
    Ok(x)
}
