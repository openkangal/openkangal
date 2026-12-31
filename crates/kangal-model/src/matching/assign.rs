// SPDX-License-Identifier: AGPL-3.0-or-later
//! One partner for each row of a square table, with the least sum: the method
//! of potentials (Kuhn and Munkres), of the third power of its size.

/// The column of each row, and the sum of their costs.
pub(crate) fn assign(cost: &[Vec<f64>]) -> (Vec<usize>, f64) {
    let n = cost.len();
    // Row and column 0 stand for "none"; the others are counted from 1.
    let (mut u, mut v) = (vec![0.0; n + 1], vec![0.0; n + 1]);
    let (mut row_of, mut way) = (vec![0usize; n + 1], vec![0usize; n + 1]);
    for row in 1..=n {
        row_of[0] = row;
        let mut at = 0;
        let mut least = vec![f64::INFINITY; n + 1];
        let mut done = vec![false; n + 1];
        loop {
            done[at] = true;
            let i = row_of[at];
            let (mut step, mut next) = (f64::INFINITY, 0);
            for j in 1..=n {
                if done[j] {
                    continue;
                }
                let now = cost[i - 1][j - 1] - u[i] - v[j];
                if now < least[j] {
                    (least[j], way[j]) = (now, at);
                }
                if least[j] < step {
                    (step, next) = (least[j], j);
                }
            }
            for j in 0..=n {
                if done[j] {
                    u[row_of[j]] += step;
                    v[j] -= step;
                } else {
                    least[j] -= step;
                }
            }
            at = next;
            if row_of[at] == 0 {
                break;
            }
        }
        while at != 0 {
            let before = way[at];
            row_of[at] = row_of[before];
            at = before;
        }
    }
    let mut out = vec![0; n];
    for j in 1..=n {
        out[row_of[j] - 1] = j - 1;
    }
    let sum = (0..n).map(|i| cost[i][out[i]]).sum();
    (out, sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_sum_is_found_though_no_row_has_its_least() {
        let table = [[1.0, 2.0, 9.0], [1.0, 4.0, 9.0], [2.0, 3.0, 5.0]].map(|r| r.to_vec());
        assert_eq!(assign(&table), (vec![1, 0, 2], 8.0));
        assert_eq!(assign(&[]), (vec![], 0.0));
    }
}
