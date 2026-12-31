// SPDX-License-Identifier: AGPL-3.0-or-later
//! Four equations.

const SIZE: usize = 4;
pub type Four = [f64; SIZE];

/// Elimination with the largest pivot.
pub fn solve(mut a: [Four; SIZE], mut b: Four) -> Option<Four> {
    for c in 0..SIZE {
        let pivot = (c..SIZE).max_by(|p, q| a[*p][c].abs().total_cmp(&a[*q][c].abs()))?;
        a.swap(c, pivot);
        b.swap(c, pivot);
        let own = a[c];
        if own[c] == 0.0 || !own[c].is_finite() {
            return None;
        }
        for r in c + 1..SIZE {
            let part = a[r][c] / own[c];
            for k in c..SIZE {
                a[r][k] -= part * own[k];
            }
            b[r] -= part * b[c];
        }
    }
    for r in (0..SIZE).rev() {
        let known: f64 = (r + 1..SIZE).map(|k| a[r][k] * b[k]).sum();
        b[r] = (b[r] - known) / a[r][r];
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::solve;

    #[test]
    fn four_equations_are_solved() {
        let a = [
            [0.0, 2.0, 0.0, 1.0],
            [1.0, 0.0, 3.0, 0.0],
            [4.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 5.0],
        ];
        let want = [1.0, -2.0, 3.0, 0.5];
        let right = a.map(|row| row.iter().zip(&want).map(|(a, x)| a * x).sum());
        let got = solve(a, right).unwrap();
        assert!(got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-13));
        assert!(solve([[0.0; 4]; 4], right).is_none());
    }
}
