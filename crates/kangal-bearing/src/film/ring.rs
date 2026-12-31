// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear equations on a closed ring: each block of unknowns touches the one
//! before and the one behind it, and the last touches the first.

/// One row of blocks: `low` and `up` are diagonals onto the blocks before and
/// behind, `mid` is the own block, row by row.
pub(super) struct Row {
    pub low: Vec<f64>,
    pub mid: Vec<f64>,
    pub up: Vec<f64>,
    pub right: Vec<f64>,
}

/// `a` (n x n) solved for the `wide - n` columns that stand behind it in rows
/// of `wide`; `None` when it has no answer.
fn eliminate(a: &mut [f64], n: usize, wide: usize) -> Option<()> {
    for k in 0..n {
        let size = |r: usize, a: &[f64]| a[r * wide + k].abs();
        let best = (k..n).max_by(|x, y| size(*x, a).total_cmp(&size(*y, a)))?;
        let pivot = a[best * wide + k];
        if !pivot.is_finite() || pivot == 0.0 {
            return None;
        }
        if best != k {
            for c in k..wide {
                a.swap(k * wide + c, best * wide + c);
            }
        }
        for c in k..wide {
            a[k * wide + c] /= pivot;
        }
        for r in (0..n).filter(|r| *r != k) {
            let f = a[r * wide + k];
            if f == 0.0 {
                continue;
            }
            for c in k..wide {
                a[r * wide + c] -= f * a[k * wide + c];
            }
        }
    }
    Some(())
}

/// `m x m` times `m x m`, taken off `from`.
fn take_off(from: &mut [f64], a: &[f64], b: &[f64], m: usize) {
    for r in 0..m {
        for k in 0..m {
            let f = a[r * m + k];
            if f != 0.0 {
                for c in 0..m {
                    from[r * m + c] -= f * b[k * m + c];
                }
            }
        }
    }
}

/// `m x m` times a vector, taken off `from`.
fn take_off_vector(from: &mut [f64], a: &[f64], v: &[f64]) {
    let m = v.len();
    for (r, out) in from.iter_mut().enumerate() {
        *out -= a[r * m..(r + 1) * m]
            .iter()
            .zip(v)
            .map(|(x, y)| x * y)
            .sum::<f64>();
    }
}

/// A block after elimination: `x = own + last · (the last block) - next · (the
/// block behind)`.
struct Open {
    own: Vec<f64>,
    last: Vec<f64>,
    next: Vec<f64>,
}

/// The unknowns, block after block. At least three rows of equal blocks.
pub(super) fn solve(rows: &[Row]) -> Option<Vec<f64>> {
    let (n, m) = (rows.len(), rows.first()?.right.len());
    let wide = 3 * m + 1;
    let mut open: Vec<Open> = Vec::with_capacity(n - 1);
    for (i, row) in rows[..n - 1].iter().enumerate() {
        // own block | next | last | right side
        let mut a = vec![0.0; m * wide];
        for r in 0..m {
            let at = r * wide;
            a[at..at + m].copy_from_slice(&row.mid[r * m..(r + 1) * m]);
            a[at + 3 * m] = row.right[r];
            if i == 0 {
                a[at + 2 * m + r] = -row.low[r];
            } else {
                let before = &open[i - 1];
                for c in 0..m {
                    a[at + c] -= row.low[r] * before.next[r * m + c];
                    a[at + 2 * m + c] -= row.low[r] * before.last[r * m + c];
                }
                a[at + 3 * m] -= row.low[r] * before.own[r];
            }
            if i == n - 2 {
                a[at + 2 * m + r] -= row.up[r];
            } else {
                a[at + m + r] = row.up[r];
            }
        }
        eliminate(&mut a, m, wide)?;
        let part = |from: usize| -> Vec<f64> {
            (0..m)
                .flat_map(|r| a[r * wide + from..r * wide + from + m].iter().copied())
                .collect()
        };
        open.push(Open {
            next: part(m),
            last: part(2 * m),
            own: (0..m).map(|r| a[r * wide + 3 * m]).collect(),
        });
    }
    // The first block by the last one alone.
    let end = open.last()?;
    let (mut own, mut last) = (end.own.clone(), end.last.clone());
    for o in open[..n - 2].iter().rev() {
        let (mut v, mut z) = (o.own.clone(), o.last.clone());
        take_off_vector(&mut v, &o.next, &own);
        take_off(&mut z, &o.next, &last, m);
        (own, last) = (v, z);
    }
    let row = &rows[n - 1];
    let mut a = vec![0.0; m * (m + 1)];
    for r in 0..m {
        let at = r * (m + 1);
        for c in 0..m {
            a[at + c] =
                row.mid[r * m + c] + row.low[r] * end.last[r * m + c] + row.up[r] * last[r * m + c];
        }
        a[at + m] = row.right[r] - row.low[r] * end.own[r] - row.up[r] * own[r];
    }
    eliminate(&mut a, m, m + 1)?;
    let closing: Vec<f64> = (0..m).map(|r| a[r * (m + 1) + m]).collect();
    let mut out = vec![0.0; n * m];
    out[(n - 1) * m..].copy_from_slice(&closing);
    let minus = |v: &[f64]| v.iter().map(|x| -x).collect::<Vec<f64>>();
    let turned = minus(&closing);
    for i in (0..n - 1).rev() {
        let mut x = open[i].own.clone();
        take_off_vector(&mut x, &open[i].last, &turned);
        if i + 2 < n {
            let behind = out[(i + 1) * m..(i + 2) * m].to_vec();
            take_off_vector(&mut x, &open[i].next, &behind);
        }
        out[i * m..(i + 1) * m].copy_from_slice(&x);
    }
    out.iter().all(|v| v.is_finite()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::{solve, Row};

    /// Coefficients without any order, put back into the equations.
    #[test]
    fn the_answer_fulfils_the_equations() {
        let (n, m) = (7, 3);
        let mut seed = 1u32;
        let mut any = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(seed >> 8) / f64::from(1u32 << 24) - 0.5
        };
        let mut rows = Vec::new();
        for _ in 0..n {
            let mut mid: Vec<f64> = (0..m * m).map(|_| any()).collect();
            (0..m).for_each(|k| mid[k * m + k] += 3.0);
            let low = (0..m).map(|_| any()).collect();
            let up = (0..m).map(|_| any()).collect();
            let right = (0..m).map(|_| any()).collect();
            rows.push(Row {
                low,
                mid,
                up,
                right,
            });
        }
        let x = solve(&rows).unwrap();
        for (i, row) in rows.iter().enumerate() {
            let (before, behind) = ((i + n - 1) % n, (i + 1) % n);
            for r in 0..m {
                let own: f64 = (0..m).map(|c| row.mid[r * m + c] * x[i * m + c]).sum();
                let sum = own + row.low[r] * x[before * m + r] + row.up[r] * x[behind * m + r];
                assert!((sum - row.right[r]).abs() < 1e-12, "{i} {r}");
            }
        }
    }
}
