// SPDX-License-Identifier: AGPL-3.0-or-later
//! Least squares by Householder reflections (G. Golub, C. Van Loan, Matrix
//! Computations, chapter 5): the coefficients that bring a sum of functions
//! nearest to values.

/// The `x` with the least |rows·x − values|. `None` when the rows do not
/// decide all of them, or there are fewer rows than columns.
pub fn fit(rows: &[Vec<f64>], values: &[f64]) -> Option<Vec<f64>> {
    let (m, n) = (rows.len(), rows.first()?.len());
    if n == 0 || m < n || values.len() != m || rows.iter().any(|r| r.len() != n) {
        return None;
    }
    // Columns of one length: a coefficient's size is not its weight.
    let size = |k: usize| rows.iter().map(|r| r[k] * r[k]).sum::<f64>().sqrt();
    let scales: Vec<f64> = (0..n).map(size).collect();
    if scales.iter().any(|s| !(s.is_finite() && *s > 0.0)) {
        return None;
    }
    let scaled = |r: &Vec<f64>| r.iter().zip(&scales).map(|(v, s)| v / s).collect();
    let mut a: Vec<Vec<f64>> = rows.iter().map(scaled).collect();
    let mut b = values.to_vec();
    for k in 0..n {
        let long = a[k..].iter().map(|r| r[k] * r[k]).sum::<f64>().sqrt();
        if long.is_nan() || long <= 1e-13 {
            return None;
        }
        let turned = if a[k][k] > 0.0 { -long } else { long };
        // The mirror's normal, in column k from row k on.
        let mut v: Vec<f64> = a[k..].iter().map(|r| r[k]).collect();
        v[0] -= turned;
        let square = v.iter().map(|x| x * x).sum::<f64>();
        for j in k..n {
            let along = v.iter().zip(&a[k..]).map(|(x, r)| x * r[j]).sum::<f64>();
            let back = 2.0 * along / square;
            for (x, r) in v.iter().zip(&mut a[k..]) {
                r[j] -= back * x;
            }
        }
        let along = v.iter().zip(&b[k..]).map(|(x, y)| x * y).sum::<f64>();
        let back = 2.0 * along / square;
        for (x, y) in v.iter().zip(&mut b[k..]) {
            *y -= back * x;
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let known = (k + 1..n).map(|j| a[k][j] * x[j]).sum::<f64>();
        x[k] = (b[k] - known) / a[k][k];
    }
    for (x, s) in x.iter_mut().zip(&scales) {
        *x /= s;
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parabola_through_many_points_is_found_again() {
        let at = |i: i32| f64::from(i) * 0.1;
        let rows: Vec<_> = (0..30).map(|i| vec![1.0, at(i), at(i).powi(2)]).collect();
        let values: Vec<_> = (0..30)
            .map(|i| 3.0 - 2.0 * at(i) + 0.5 * at(i).powi(2))
            .collect();
        let x = fit(&rows, &values).unwrap();
        for (got, want) in x.iter().zip([3.0, -2.0, 0.5]) {
            assert!((got - want).abs() < 1e-11, "{got}");
        }
    }

    #[test]
    fn columns_that_say_the_same_are_refused() {
        let rows: Vec<_> = (0..5)
            .map(|i| vec![f64::from(i), 2.0 * f64::from(i)])
            .collect();
        assert_eq!(fit(&rows, &[0.0; 5]), None);
        assert_eq!(fit(&[vec![1.0, 2.0]], &[1.0]), None);
    }
}
