// SPDX-License-Identifier: AGPL-3.0-or-later
//! Symmetric systems that may say the same thing twice: the equations of a
//! mechanism with more joints than it needs. A Cholesky factorisation with
//! pivots finds how many of them are independent (Higham, "Analysis of the
//! Cholesky decomposition of a semi-definite matrix", 1990).

/// Below this part of the largest pivot an equation says nothing new. The
/// pivot is the square of how far the equation is from the others.
const DEPENDENT: f64 = 1e-11;

/// `P' A P = L L'` of a symmetric matrix without negative eigenvalues.
#[derive(Clone, Debug)]
pub(crate) struct Factor {
    n: usize,
    /// How many equations are independent.
    pub rank: usize,
    /// The equation at each place: the independent ones first.
    order: Vec<usize>,
    /// By rows, the lower part; columns beyond the rank mean nothing.
    l: Vec<f64>,
}

impl Factor {
    /// Of the `n` by `n` matrix `a`, given by rows.
    pub fn new(mut a: Vec<f64>, n: usize) -> Factor {
        let mut order: Vec<usize> = (0..n).collect();
        let largest = (0..n).map(|i| a[i * n + i]).fold(0.0, f64::max);
        let least = DEPENDENT * largest;
        let mut rank = 0;
        while rank < n {
            let k = rank;
            let pivot = (k..n).max_by(|&i, &j| a[i * n + i].total_cmp(&a[j * n + j]));
            let p = pivot.unwrap_or(k);
            let d = a[p * n + p];
            if d.is_nan() || d <= least {
                break;
            }
            if p != k {
                for c in 0..n {
                    a.swap(k * n + c, p * n + c);
                }
                for r in 0..n {
                    a.swap(r * n + k, r * n + p);
                }
                order.swap(k, p);
            }
            let root = d.sqrt();
            a[k * n + k] = root;
            for i in k + 1..n {
                a[i * n + k] /= root;
            }
            for i in k + 1..n {
                let by = a[i * n + k];
                if by != 0.0 {
                    for j in k + 1..=i {
                        a[i * n + j] -= by * a[j * n + k];
                    }
                }
            }
            // The swaps read both halves of what is left.
            for i in k + 1..n {
                for j in k + 1..i {
                    a[j * n + i] = a[i * n + j];
                }
            }
            rank += 1;
        }
        Factor {
            n,
            rank,
            order,
            l: a,
        }
    }

    fn at(&self, i: usize, j: usize) -> f64 {
        self.l[i * self.n + j]
    }

    /// `L1' x = y` for the independent part, in place.
    fn back(&self, y: &mut [f64]) {
        for i in (0..self.rank).rev() {
            let known: f64 = (i + 1..self.rank).map(|j| self.at(j, i) * y[j]).sum();
            y[i] = (y[i] - known) / self.at(i, i);
        }
    }

    /// A solution, 0 where an equation depends on others, and the largest
    /// contradiction: what is left of a dependent equation.
    pub fn solve(&self, b: &[f64]) -> (Vec<f64>, f64) {
        let mut y = vec![0.0; self.rank];
        for i in 0..self.rank {
            let known: f64 = (0..i).map(|j| self.at(i, j) * y[j]).sum();
            y[i] = (b[self.order[i]] - known) / self.at(i, i);
        }
        let mut left: f64 = 0.0;
        for i in self.rank..self.n {
            let said: f64 = (0..self.rank).map(|j| self.at(i, j) * y[j]).sum();
            left = kangal_field::larger(left, (b[self.order[i]] - said).abs());
        }
        self.back(&mut y);
        let mut x = vec![0.0; self.n];
        for (i, v) in y.into_iter().enumerate() {
            x[self.order[i]] = v;
        }
        (x, left)
    }

    /// The combinations of the equations that say nothing: one vector for
    /// each dependent equation.
    pub fn nothing(&self) -> Vec<Vec<f64>> {
        let one = |d: usize| {
            let mut y: Vec<f64> = (0..self.rank).map(|j| -self.at(d, j)).collect();
            self.back(&mut y);
            let mut x = vec![0.0; self.n];
            for (i, v) in y.into_iter().enumerate() {
                x[self.order[i]] = v;
            }
            x[self.order[d]] = 1.0;
            x
        };
        (self.rank..self.n).map(one).collect()
    }
}

/// `x` less its part along `nothing`: the shortest of all solutions.
pub(crate) fn shortest(x: &mut [f64], nothing: &[Vec<f64>]) {
    let k = nothing.len();
    if k == 0 {
        return;
    }
    let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    let mut gram = Vec::with_capacity(k * k);
    for a in nothing {
        gram.extend(nothing.iter().map(|b| dot(a, b)));
    }
    let along: Vec<f64> = nothing.iter().map(|a| dot(a, x)).collect();
    let (by, _) = Factor::new(gram, k).solve(&along);
    for (a, by) in nothing.iter().zip(by) {
        for (x, a) in x.iter_mut().zip(a) {
            *x -= by * a;
        }
    }
}

/// The values and vectors of a symmetric matrix, both by rows: vector `i` is
/// column `i`. Turned to a diagonal pair by pair (Jacobi), which keeps small
/// values as exact as large ones; for a handful of rows.
pub(crate) fn symmetric(mut a: Vec<f64>, n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut vectors = vec![0.0; n * n];
    for i in 0..n {
        vectors[i * n + i] = 1.0;
    }
    for _ in 0..60 {
        let mut turned = false;
        for p in 0..n {
            for q in p + 1..n {
                let (app, aqq, apq) = (a[p * n + p], a[q * n + q], a[p * n + q]);
                if apq == 0.0 || apq.abs() <= f64::EPSILON * (app.abs() * aqq.abs()).sqrt() {
                    continue;
                }
                turned = true;
                let t = 0.5 * (aqq - app) / apq;
                let t = t.signum() / (t.abs() + t.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                for k in 0..n {
                    let (x, y) = (a[k * n + p], a[k * n + q]);
                    (a[k * n + p], a[k * n + q]) = (c * x - s * y, s * x + c * y);
                }
                for k in 0..n {
                    let (x, y) = (a[p * n + k], a[q * n + k]);
                    (a[p * n + k], a[q * n + k]) = (c * x - s * y, s * x + c * y);
                    let (x, y) = (vectors[k * n + p], vectors[k * n + q]);
                    (vectors[k * n + p], vectors[k * n + q]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
        if !turned {
            break;
        }
    }
    ((0..n).map(|i| a[i * n + i]).collect(), vectors)
}

/// How fast the fastest motion of `x'' + D x' + A x = 0` grows, 1/s: the
/// largest real part of its roots. At or near 0 none does. `A` and `D` need
/// not be the same both ways.
///
/// The motion over a short time is a matrix; put after itself again and again
/// it covers a time so long that only its fastest part is left.
pub(crate) fn growth(stiffness: &[f64], damping: &[f64], n: usize) -> f64 {
    let size = |a: &[f64]| kangal_field::largest(a.iter().map(|v| v.abs()));
    // Speeds in the measure of the places.
    let w = size(stiffness).sqrt().max(size(damping));
    if n == 0 || w <= 0.0 {
        return 0.0;
    }
    let m = 2 * n;
    // So short that the series ends soon.
    let time = 1.0 / m as f64;
    let mut step = vec![0.0; m * m];
    for i in 0..n {
        step[i * m + n + i] = time;
        for k in 0..n {
            step[(n + i) * m + k] = -time * stiffness[i * n + k] / (w * w);
            step[(n + i) * m + n + k] = -time * damping[i * n + k] / w;
        }
    }
    let one = |i: usize| f64::from(u8::from(i / m == i % m));
    let mut whole: Vec<f64> = (0..m * m).map(one).collect();
    let mut term = whole.clone();
    for k in 1..=TERMS {
        term = product(&term, &step, m);
        term.iter_mut().for_each(|v| *v /= k as f64);
        whole.iter_mut().zip(&term).for_each(|(o, t)| *o += t);
    }
    let mut gained = 0.0;
    for _ in 0..DOUBLINGS {
        whole = product(&whole, &whole, m);
        let largest = size(&whole);
        gained = 2.0 * gained + largest.ln();
        whole.iter_mut().for_each(|v| *v /= largest);
    }
    w * gained / (time * 2f64.powi(DOUBLINGS))
}

const TERMS: usize = 20;
const DOUBLINGS: i32 = 40;

fn product(a: &[f64], b: &[f64], n: usize) -> Vec<f64> {
    let of = |i: usize| (0..n).map(|k| a[i / n * n + k] * b[k * n + i % n]).sum();
    (0..n * n).map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Roots worked out by hand: `s² + 2 s + 5`, `s² - s + 4`, `s² - 4`; and
    /// `s² = -(3 +- 4i)`, whose larger real part is 1.
    #[test]
    fn the_fastest_motion_says_how_it_grows() {
        let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-6, "{got} for {want}");
        near(growth(&[5.0], &[2.0], 1), -1.0);
        near(growth(&[4.0], &[-1.0], 1), 0.5);
        near(growth(&[-4.0], &[0.0], 1), 2.0);
        near(growth(&[4.0], &[0.0], 1), 0.0);
        near(growth(&[3.0, 4.0, -4.0, 3.0], &[0.0; 4], 2), 1.0);
        near(growth(&[300.0, 400.0, -400.0, 300.0], &[0.0; 4], 2), 10.0);
    }

    /// `B B'` of three independent rows and two made of them.
    fn rows() -> Vec<[f64; 4]> {
        let (a, b, c) = (
            [1.0, 2.0, 0.0, 1.0],
            [0.0, 1.0, 3.0, -1.0],
            [2.0, 0.0, 1.0, 0.5],
        );
        let mix = |p: f64, q: f64| std::array::from_fn(|i| p * a[i] + q * b[i]);
        vec![a, mix(1.0, -1.0), b, c, mix(0.5, 2.0)]
    }

    fn square(rows: &[[f64; 4]]) -> Vec<f64> {
        let dot = |a: &[f64; 4], b: &[f64; 4]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
        let mut out = Vec::new();
        for a in rows {
            out.extend(rows.iter().map(|b| dot(a, b)));
        }
        out
    }

    fn times(a: &[f64], x: &[f64]) -> Vec<f64> {
        let n = x.len();
        (0..n)
            .map(|i| (0..n).map(|j| a[i * n + j] * x[j]).sum())
            .collect()
    }

    #[test]
    fn dependent_equations_are_counted_and_solved() {
        let a = square(&rows());
        let f = Factor::new(a.clone(), 5);
        assert_eq!(f.rank, 3);
        let b = times(&a, &[1.0, -2.0, 0.5, 3.0, 1.0]);
        let (mut x, left) = f.solve(&b);
        assert!(left < 1e-10, "{left}");
        let nothing = f.nothing();
        assert_eq!(nothing.len(), 2);
        for n in &nothing {
            assert!(times(&a, n).iter().all(|v| v.abs() < 1e-10));
        }
        let before: f64 = x.iter().map(|v| v * v).sum();
        shortest(&mut x, &nothing);
        assert!(x.iter().map(|v| v * v).sum::<f64>() < before);
        for (got, want) in times(&a, &x).iter().zip(&b) {
            assert!((got - want).abs() < 1e-9, "{got} {want}");
        }
        for n in &nothing {
            let along: f64 = n.iter().zip(&x).map(|(a, b)| a * b).sum();
            assert!(along.abs() < 1e-10);
        }
    }

    /// A chain of three with ends held: `2 - 2 cos(k pi / 4)`.
    #[test]
    fn a_symmetric_matrix_has_its_values_and_vectors() {
        let a = vec![2.0, -1.0, 0.0, -1.0, 2.0, -1.0, 0.0, -1.0, 2.0];
        let (values, vectors) = symmetric(a.clone(), 3);
        for (i, value) in values.iter().enumerate() {
            let own: Vec<f64> = (0..3).map(|k| vectors[k * 3 + i]).collect();
            for (got, x) in times(&a, &own).iter().zip(&own) {
                assert!((got - value * x).abs() < 1e-13);
            }
        }
        let mut values = values;
        values.sort_by(f64::total_cmp);
        for (got, k) in values.iter().zip([1.0, 2.0, 3.0]) {
            let want = 2.0 - 2.0 * (k * std::f64::consts::FRAC_PI_4).cos();
            assert!((got - want).abs() < 1e-13);
        }
        assert_eq!(symmetric(Vec::new(), 0), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_contradiction_shows() {
        let f = Factor::new(vec![1.0, 1.0, 1.0, 1.0], 2);
        assert_eq!(f.rank, 1);
        assert!(f.solve(&[1.0, 1.0]).1 < 1e-15);
        assert!((f.solve(&[1.0, 3.0]).1 - 2.0).abs() < 1e-12);
    }
}
