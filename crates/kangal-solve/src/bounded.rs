// SPDX-License-Identifier: AGPL-3.0-or-later
//! The most a sum can reach between bounds: maximise `c · x` with `A x <= b`, `x` of
//! any sign and `b` not below zero, so that `x = 0` is allowed. A simplex table with
//! Bland's rule, which cannot go in circles (Bland, Mathematics of Operations Research
//! 2, 1977). For the few unknowns and rows of the play in joints (rigid_room.rs).

/// Smaller than this counts as nought in the table.
const NIL: f64 = 1e-11;
const MOST_STEPS: usize = 20_000;

/// `None`: the sum has no end, or `b` is below zero somewhere.
pub(crate) fn most(c: &[f64], rows: &[Vec<f64>], b: &[f64]) -> Option<f64> {
    let (n, m) = (c.len(), rows.len());
    let size = c.iter().fold(0.0f64, |s, v| s.max(v.abs()));
    if size == 0.0 {
        return Some(0.0);
    }
    if b.iter().any(|b| !(*b >= 0.0)) {
        return None;
    }
    // Each unknown as the difference of two that are not below zero, then a
    // slack for every row, then the right side.
    let width = 2 * n + m + 1;
    let mut table: Vec<Vec<f64>> = Vec::with_capacity(m);
    for (i, (row, b)) in rows.iter().zip(b).enumerate() {
        let mut line = vec![0.0; width];
        // Rows of one size: the choice of the row does not hang on units.
        let scale = row.iter().fold(0.0f64, |s, v| s.max(v.abs()));
        let scale = if scale > 0.0 { 1.0 / scale } else { 1.0 };
        for (j, v) in row.iter().enumerate() {
            line[2 * j] = v * scale;
            line[2 * j + 1] = -v * scale;
        }
        line[2 * n + i] = 1.0;
        line[width - 1] = b * scale;
        table.push(line);
    }
    let mut goal = vec![0.0; width];
    for (j, v) in c.iter().enumerate() {
        goal[2 * j] = -v / size;
        goal[2 * j + 1] = v / size;
    }
    let mut basis: Vec<usize> = (0..m).map(|i| 2 * n + i).collect();
    for _ in 0..MOST_STEPS {
        let Some(enters) = (0..width - 1).find(|j| goal[*j] < -NIL) else {
            return Some(goal[width - 1] * size);
        };
        let mut leaves: Option<(usize, f64)> = None;
        for (i, line) in table.iter().enumerate() {
            if line[enters] <= NIL {
                continue;
            }
            let ratio = line[width - 1] / line[enters];
            let better = leaves.is_none_or(|(at, best)| {
                ratio < best - NIL || (ratio <= best + NIL && basis[i] < basis[at])
            });
            if better {
                leaves = Some((i, ratio));
            }
        }
        let (at, _) = leaves?;
        let pivot = table[at][enters];
        table[at].iter_mut().for_each(|v| *v /= pivot);
        let own = table[at].clone();
        let clear = |line: &mut Vec<f64>| {
            let f = line[enters];
            if f != 0.0 {
                line.iter_mut().zip(&own).for_each(|(v, o)| *v -= f * o);
            }
        };
        for (i, line) in table.iter_mut().enumerate() {
            if i != at {
                clear(line);
            }
        }
        clear(&mut goal);
        basis[at] = enters;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corner_farthest_out() {
        // 3x + 5y with x <= 4, 2y <= 12, 3x + 2y <= 18: 36 at (2, 6).
        let rows = [vec![1.0, 0.0], vec![0.0, 2.0], vec![3.0, 2.0]];
        let v = most(&[3.0, 5.0], &rows, &[4.0, 12.0, 18.0]).unwrap();
        assert!((v - 36.0).abs() < 1e-9, "{v}");
        // The unknowns may go below zero.
        let box_ = [vec![1.0], vec![-1.0]];
        let v = most(&[-2.0], &box_, &[1.0, 3.0]).unwrap();
        assert!((v - 6.0).abs() < 1e-9, "{v}");
    }

    #[test]
    fn no_room_and_no_end() {
        let rows = [vec![1.0, 1.0], vec![-1.0, -1.0]];
        assert_eq!(most(&[1.0, 1.0], &rows, &[0.0, 0.0]), Some(0.0));
        assert_eq!(most(&[1.0, 0.0], &rows, &[1.0, 1.0]), None);
        assert_eq!(most(&[0.0, 0.0], &[], &[]), Some(0.0));
        assert_eq!(most(&[1.0], &[vec![1.0]], &[-1.0]), None);
    }
}
