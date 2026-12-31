// SPDX-License-Identifier: AGPL-3.0-or-later
//! Columns of numbers, one for each run: what follows from what, and least
//! squares by orthogonal columns (Golub and Van Loan, "Matrix Computations",
//! chapter 5: Gram-Schmidt done twice).

/// Of a column so much must be left beside the others, or it follows from
/// them.
const NOTHING: f64 = 1e-8;

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Orthogonal columns of length 1 that span those added, and how the added
/// ones are made of them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Span {
    pub across: Vec<Vec<f64>>,
    /// For each column added its parts along `across`, up to its own.
    made: Vec<Vec<f64>>,
}

impl Span {
    /// Of all `columns` that do not follow from those before them.
    pub fn of(columns: &[Vec<f64>]) -> Span {
        let mut out = Span::default();
        for c in columns {
            out.add(c);
        }
        out
    }

    /// The parts of `column` along the span, and what is left of it.
    fn apart(&self, column: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let mut left = column.to_vec();
        let mut parts = vec![0.0; self.across.len()];
        for _ in 0..2 {
            for (part, q) in parts.iter_mut().zip(&self.across) {
                let own = dot(q, &left);
                *part += own;
                left.iter_mut().zip(q).for_each(|(l, q)| *l -= own * q);
            }
        }
        (parts, left)
    }

    /// False when it follows from those there are: it is not added.
    pub fn add(&mut self, column: &[f64]) -> bool {
        let size = dot(column, column).sqrt();
        let (mut parts, mut left) = self.apart(column);
        let length = dot(&left, &left).sqrt();
        if !(length > NOTHING * size) {
            return false;
        }
        left.iter_mut().for_each(|l| *l /= length);
        parts.push(length);
        self.across.push(left);
        self.made.push(parts);
        true
    }

    /// How much of `column` does not follow from the span, 0 to 1, by
    /// squares.
    pub fn beside(&self, column: &[f64]) -> f64 {
        let whole = dot(column, column);
        let (_, left) = self.apart(column);
        match whole > 0.0 {
            true => dot(&left, &left) / whole,
            false => 0.0,
        }
    }

    /// How often each added column is taken so that their sum is nearest to
    /// `values`.
    pub fn weights(&self, values: &[f64]) -> Vec<f64> {
        let along: Vec<f64> = self.across.iter().map(|q| dot(q, values)).collect();
        let count = along.len();
        let mut out = vec![0.0; count];
        for j in (0..count).rev() {
            let known: f64 = (j + 1..count).map(|k| self.made[k][j] * out[k]).sum();
            out[j] = (along[j] - known) / self.made[j][j];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn least_squares_and_what_follows() {
        let one = vec![1.0; 4];
        let x = vec![0.0, 1.0, 2.0, 3.0];
        let mut span = Span::of(&[one.clone(), x.clone()]);
        // By hand: the line nearest to 1, 2, 2, 4 is 0.9 + 0.9 x.
        let w = span.weights(&[1.0, 2.0, 2.0, 4.0]);
        assert!((w[0] - 0.9).abs() < 1e-12 && (w[1] - 0.9).abs() < 1e-12);
        let both: Vec<f64> = x.iter().map(|x| 2.0 - 3.0 * x).collect();
        assert!(span.beside(&both) < 1e-12);
        assert!(!span.add(&both));
        assert!(span.add(&[0.0, 1.0, 4.0, 9.0]));
    }
}
