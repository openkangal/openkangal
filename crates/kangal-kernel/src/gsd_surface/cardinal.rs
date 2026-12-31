// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cubic spline through values at given places as a linear function of
//! those values (docs/design/gsd-depth.md §1): the same weights serve every
//! point of a section, so a loft along a spine is a sum over its sections.

/// The spline's weights: C2 through all the values, its end slopes given or
/// free (no curvature at the end); past the ends it runs on straight.
#[derive(Clone, Debug)]
pub(super) struct Cardinal {
    at: Vec<f64>,
    /// Per place, the second derivative there as a function of the values
    /// and the two end slopes (`n + 2` columns).
    second: Vec<Vec<f64>>,
}

/// The weights at one place.
#[derive(Clone, Debug)]
pub(super) struct Weights {
    pub values: Vec<f64>,
    /// Of the slopes at the first and the last place.
    pub start: f64,
    pub end: f64,
}

impl Cardinal {
    /// Over the increasing places `at` (two at least); `slopes`: the first
    /// and the last slope are given.
    pub fn new(at: &[f64], slopes: [bool; 2]) -> Cardinal {
        let n = at.len();
        let m = n + 2;
        // Tridiagonal: lower, diagonal, upper and the right hand sides.
        let (mut lo, mut di, mut up) = (vec![0.0; n], vec![1.0; n], vec![0.0; n]);
        let mut rhs = vec![vec![0.0; m]; n];
        for k in 1..n - 1 {
            let (h0, h1) = (at[k] - at[k - 1], at[k + 1] - at[k]);
            lo[k] = h0;
            di[k] = 2.0 * (h0 + h1);
            up[k] = h1;
            rhs[k][k - 1] += 6.0 / h0;
            rhs[k][k] -= 6.0 / h0 + 6.0 / h1;
            rhs[k][k + 1] += 6.0 / h1;
        }
        if slopes[0] {
            let h = at[1] - at[0];
            di[0] = 2.0 * h;
            up[0] = h;
            rhs[0][1] = 6.0 / h;
            rhs[0][0] = -6.0 / h;
            rhs[0][n] = -6.0;
        }
        if slopes[1] {
            let h = at[n - 1] - at[n - 2];
            di[n - 1] = 2.0 * h;
            lo[n - 1] = h;
            rhs[n - 1][n - 1] = -6.0 / h;
            rhs[n - 1][n - 2] = 6.0 / h;
            rhs[n - 1][n + 1] = 6.0;
        }
        for k in 1..n {
            let f = lo[k] / di[k - 1];
            di[k] -= f * up[k - 1];
            let before = rhs[k - 1].clone();
            for (x, b) in rhs[k].iter_mut().zip(before) {
                *x -= f * b;
            }
        }
        let mut second = vec![vec![0.0; m]; n];
        for k in (0..n).rev() {
            for j in 0..m {
                let next = if k + 1 < n { second[k + 1][j] } else { 0.0 };
                second[k][j] = (rhs[k][j] - up[k] * next) / di[k];
            }
        }
        Cardinal {
            at: at.to_vec(),
            second,
        }
    }

    fn gather(&self, f: impl Fn(usize) -> f64) -> Weights {
        let n = self.at.len();
        Weights {
            values: (0..n).map(&f).collect(),
            start: f(n),
            end: f(n + 1),
        }
    }

    /// The weights of the value at `w`.
    pub fn value(&self, w: f64) -> Weights {
        let n = self.at.len();
        let (first, last) = (self.at[0], self.at[n - 1]);
        if w < first || w > last {
            let end = if w < first { first } else { last };
            let (v, d) = (self.value(end), self.slope(end));
            let run = w - end;
            return Weights {
                values: v
                    .values
                    .iter()
                    .zip(&d.values)
                    .map(|(a, b)| a + run * b)
                    .collect(),
                start: v.start + run * d.start,
                end: v.end + run * d.end,
            };
        }
        let (k, h, a, b) = self.span(w);
        self.gather(|j| {
            let own = if j == k {
                a
            } else if j == k + 1 {
                b
            } else {
                0.0
            };
            own + h * h / 6.0
                * ((a * a * a - a) * self.second[k][j] + (b * b * b - b) * self.second[k + 1][j])
        })
    }

    /// The weights of the slope at `w`, a place between the ends.
    pub fn slope(&self, w: f64) -> Weights {
        let (k, h, a, b) = self.span(w);
        self.gather(|j| {
            let own = if j == k {
                -1.0 / h
            } else if j == k + 1 {
                1.0 / h
            } else {
                0.0
            };
            own + h / 6.0
                * ((1.0 - 3.0 * a * a) * self.second[k][j]
                    + (3.0 * b * b - 1.0) * self.second[k + 1][j])
        })
    }

    /// The span holding `w`, its width and the shares of its two ends.
    fn span(&self, w: f64) -> (usize, f64, f64, f64) {
        let n = self.at.len();
        let k = self
            .at
            .partition_point(|&x| x <= w)
            .saturating_sub(1)
            .min(n - 2);
        let h = self.at[k + 1] - self.at[k];
        let b = (w - self.at[k]) / h;
        (k, h, 1.0 - b, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cubic is reproduced from its values and end slopes, and run on
    /// straight past the ends.
    #[test]
    fn a_cubic_comes_back_from_its_values_and_slopes() {
        let f = |x: f64| 1.0 + 2.0 * x - 0.7 * x * x + 0.3 * x * x * x;
        let d = |x: f64| 2.0 - 1.4 * x + 0.9 * x * x;
        let at = [0.0, 0.7, 1.9, 3.0];
        let c = Cardinal::new(&at, [true, true]);
        let sum = |w: &Weights| -> f64 {
            w.values.iter().zip(at).map(|(a, x)| a * f(x)).sum::<f64>()
                + w.start * d(0.0)
                + w.end * d(3.0)
        };
        for k in 0..=30 {
            let x = 3.0 * f64::from(k) / 30.0;
            assert!((sum(&c.value(x)) - f(x)).abs() < 1e-12, "{x}");
            assert!((sum(&c.slope(x)) - d(x)).abs() < 1e-12, "{x}");
        }
        assert!((sum(&c.value(4.0)) - (f(3.0) + d(3.0))).abs() < 1e-12);
        // Two values, free ends: the straight line.
        let two = Cardinal::new(&[0.0, 2.0], [false, false]).value(0.5);
        assert!((two.values[0] - 0.75).abs() < 1e-15 && (two.values[1] - 0.25).abs() < 1e-15);
    }
}
