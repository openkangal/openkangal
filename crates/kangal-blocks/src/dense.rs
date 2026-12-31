// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linear equations with a full matrix: a diagram has few unknowns.

/// A factored matrix.
pub struct Factored {
    n: usize,
    a: Vec<f64>,
    /// The row each step took, and by what rows were scaled.
    rows: Vec<usize>,
    scale: Vec<f64>,
}

/// Below this part of its row a pivot is nothing but rounding.
const NOTHING: f64 = 1e-13;

/// Factors `a`, row by row. `Err` says the unknown nothing decides.
pub fn factor(n: usize, mut a: Vec<f64>) -> Result<Factored, usize> {
    let mut scale = Vec::with_capacity(n);
    for r in 0..n {
        let row = &mut a[r * n..(r + 1) * n];
        let most = row.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let by = if most > 0.0 { 1.0 / most } else { 1.0 };
        row.iter_mut().for_each(|v| *v *= by);
        scale.push(by);
    }
    let mut rows = Vec::with_capacity(n);
    for k in 0..n {
        let size = |r: usize| a[r * n + k].abs();
        let best = (k..n).max_by(|x, y| size(*x).total_cmp(&size(*y)));
        let best = best.unwrap_or(k);
        // What is no number is no pivot either.
        if !(size(best) > NOTHING && size(best).is_finite()) {
            return Err(k);
        }
        rows.push(best);
        if best != k {
            for c in 0..n {
                a.swap(k * n + c, best * n + c);
            }
        }
        let (above, below) = a.split_at_mut((k + 1) * n);
        let pivot = &above[k * n..];
        for row in below.chunks_exact_mut(n) {
            let by = row[k] / pivot[k];
            row[k] = by;
            if by != 0.0 {
                for c in k + 1..n {
                    row[c] -= by * pivot[c];
                }
            }
        }
    }
    Ok(Factored { n, a, rows, scale })
}

impl Factored {
    /// Puts the solution in place of the right side.
    pub fn solve(&self, b: &mut [f64]) {
        let n = self.n;
        b.iter_mut().zip(&self.scale).for_each(|(v, s)| *v *= s);
        for (k, best) in self.rows.iter().enumerate() {
            b.swap(k, *best);
        }
        for r in 1..n {
            let row = &self.a[r * n..r * n + r];
            let known: f64 = row.iter().zip(&*b).map(|(a, x)| a * x).sum();
            b[r] -= known;
        }
        for r in (0..n).rev() {
            let row = &self.a[r * n..(r + 1) * n];
            let known: f64 = row[r + 1..]
                .iter()
                .zip(&b[r + 1..])
                .map(|(a, x)| a * x)
                .sum();
            b[r] = (b[r] - known) / row[r];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equations_are_solved_and_an_undecided_one_is_named() {
        // x + 2y = 5, 3y + z = 7, 4x = 4: 1, 2, 1.
        let a = vec![1.0, 2.0, 0.0, 0.0, 3.0, 1.0, 4.0, 0.0, 0.0];
        let mut b = [5.0, 7.0, 4.0];
        factor(3, a).ok().unwrap().solve(&mut b);
        for (x, exact) in b.iter().zip([1.0, 2.0, 1.0]) {
            assert!((x - exact).abs() < 1e-14, "{b:?}");
        }
        assert_eq!(factor(2, vec![1.0, 1.0, 2.0, 2.0]).err(), Some(1));
        assert!(factor(1, vec![f64::NAN]).is_err());
        assert!(factor(0, Vec::new()).is_ok());
    }
}
