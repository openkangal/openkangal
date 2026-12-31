// SPDX-License-Identifier: AGPL-3.0-or-later
//! Both ends of eigenvalues that are known (docs/design/loaded-states.md,
//! "Buckling").

use super::*;

/// `A = 1`, `G = diag(g)`: the eigenvalues are `g`.
struct Diagonal(Vec<f64>);

impl SignedPencil for Diagonal {
    fn size(&self) -> usize {
        self.0.len()
    }
    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        Ok(b.to_vec())
    }
    fn metric(&self, x: &[f64], y: &mut [f64]) {
        y.copy_from_slice(x);
    }
    fn load(&self, x: &[f64], y: &mut [f64]) {
        for ((y, x), g) in y.iter_mut().zip(x).zip(&self.0) {
            *y = g * x;
        }
    }
}

/// More factors alike than the search has starting vectors.
#[test]
fn factors_that_occur_seven_times_are_found_at_both_ends() {
    let mut g = vec![1.0; 7];
    g.extend([-2.0; 7]);
    g.extend((2..100).map(|i| 1.0 / f64::from(i)));
    g.extend((2..100).map(|i| -1.0 / f64::from(i)));
    let wanted = Wanted {
        positive: 8,
        negative: 8,
        ignored: 1e-3,
    };
    let found = ends(&Diagonal(g), wanted, &|| false).unwrap();
    let theta: Vec<f64> = found.pairs.iter().map(|q| q.theta).collect();
    println!("{theta:?}");
    let mut want = vec![1.0; 7];
    want.push(0.5);
    want.extend([-2.0; 7]);
    want.push(-0.5);
    assert!(found.complete && theta.len() == want.len());
    assert!(theta.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-9));
}
