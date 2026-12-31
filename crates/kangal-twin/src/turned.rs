// SPDX-License-Identifier: AGPL-3.0-or-later

/// The values and vectors of a symmetric matrix, by turning it until only its
/// diagonal is left (Jacobi). For a handful of unknowns.
pub fn own_values(n: usize, mut a: Vec<f64>) -> Vec<(f64, Vec<f64>)> {
    let mut v = vec![0.0; n * n];
    (0..n).for_each(|i| v[i * n + i] = 1.0);
    for _ in 0..60 {
        let mut turned = false;
        for p in 0..n {
            for q in p + 1..n {
                let (own, sizes) = (a[p * n + q], a[p * n + p] * a[q * n + q]);
                if own == 0.0 || own * own <= 1e-32 * sizes {
                    continue;
                }
                turned = true;
                let half = 0.5 * (a[q * n + q] - a[p * n + p]) / own;
                let t = half.signum() / (half.abs() + half.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                for k in 0..n {
                    let (x, y) = (a[k * n + p], a[k * n + q]);
                    (a[k * n + p], a[k * n + q]) = (c * x - s * y, s * x + c * y);
                }
                for k in 0..n {
                    let (x, y) = (a[p * n + k], a[q * n + k]);
                    (a[p * n + k], a[q * n + k]) = (c * x - s * y, s * x + c * y);
                    let (x, y) = (v[k * n + p], v[k * n + q]);
                    (v[k * n + p], v[k * n + q]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
        if !turned {
            break;
        }
    }
    let one = |i: usize| (a[i * n + i], (0..n).map(|k| v[k * n + i]).collect());
    let mut out: Vec<(f64, Vec<f64>)> = (0..n).map(one).collect();
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_matrix_has_its_known_values() {
        let own = own_values(3, vec![2.0, 1.0, 0.0, 1.0, 2.0, 0.0, 0.0, 0.0, 5.0]);
        for (o, known) in own.iter().zip([1.0, 3.0, 5.0]) {
            assert!((o.0 - known).abs() < 1e-13, "{own:?}");
        }
        assert!((own[0].1[0] + own[0].1[1]).abs() < 1e-13);
    }
}
