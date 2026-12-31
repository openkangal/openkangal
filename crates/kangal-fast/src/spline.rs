// SPDX-License-Identifier: AGPL-3.0-or-later
//! A smooth course of cubic pieces through points; at both ends the first two
//! pieces are one (de Boor 1978, "not a knot").

use crate::dense::least_one;

/// The second slope at each point.
pub(crate) struct Spline {
    x: Vec<f64>,
    y: Vec<f64>,
    bent: Vec<f64>,
}

impl Spline {
    /// None: fewer than four points, or not rising.
    pub(crate) fn new(x: &[f64], y: &[f64]) -> Option<Spline> {
        let n = x.len();
        if n < 4 || y.len() != n || x.windows(2).any(|w| !(w[0] < w[1])) {
            return None;
        }
        let h: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
        let slope: Vec<f64> = (0..n - 1).map(|i| (y[i + 1] - y[i]) / h[i]).collect();
        let mut rows = vec![vec![0.0; n]; n];
        let mut b = vec![0.0; n];
        for (row, i) in [(0, 0), (n - 1, n - 3)] {
            rows[row][i] = h[i + 1];
            rows[row][i + 1] = -(h[i] + h[i + 1]);
            rows[row][i + 2] = h[i];
        }
        for i in 1..n - 1 {
            rows[i][i - 1] = h[i - 1];
            rows[i][i] = 2.0 * (h[i - 1] + h[i]);
            rows[i][i + 1] = h[i];
            b[i] = 6.0 * (slope[i] - slope[i - 1]);
        }
        Some(Spline {
            bent: least_one(&rows, &b)?,
            x: x.to_vec(),
            y: y.to_vec(),
        })
    }

    /// The value and the slope at `at`; beyond the ends the end pieces go on.
    pub(crate) fn at(&self, at: f64) -> [f64; 2] {
        let last = self.x.len() - 2;
        let i = self.x[1..=last].iter().take_while(|x| **x <= at).count();
        let (h, d) = (self.x[i + 1] - self.x[i], at - self.x[i]);
        let (m, n) = (self.bent[i], self.bent[i + 1]);
        let start = (self.y[i + 1] - self.y[i]) / h - h * (2.0 * m + n) / 6.0;
        let third = (n - m) / h;
        [
            self.y[i] + d * (start + d * (m / 2.0 + d * third / 6.0)),
            start + d * (m + d * third / 2.0),
        ]
    }

    /// The area under it from the first point to each point.
    pub(crate) fn areas(&self) -> Vec<f64> {
        let mut sum = 0.0;
        let mut out = vec![0.0];
        for i in 0..self.x.len() - 1 {
            let h = self.x[i + 1] - self.x[i];
            sum += h * (self.y[i] + self.y[i + 1]) / 2.0
                - h.powi(3) * (self.bent[i] + self.bent[i + 1]) / 24.0;
            out.push(sum);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cubic_comes_back_with_its_slope_and_area() {
        let f = |x: f64| x.powi(3) - 2.0 * x + 1.0;
        let x = [0.0, 0.5, 1.5, 2.0, 3.0];
        let own = Spline::new(&x, &x.map(f)).unwrap();
        for at in [0.2, 1.0, 1.9, 3.0] {
            let [v, slope] = own.at(at);
            assert!((v - f(at)).abs() < 1e-12);
            assert!((slope - (3.0 * at * at - 2.0)).abs() < 1e-11);
        }
        // x⁴/4 - x² + x at 3.
        assert!((own.areas()[4] - 14.25).abs() < 1e-11);
    }
}
