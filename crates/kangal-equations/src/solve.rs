// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small full matrices, row by row.

/// Puts the solution of `a x = b` into `b`; false: nothing decides it.
pub fn eliminate(a: &mut [f64], b: &mut [f64]) -> bool {
    let n = b.len();
    for r in 0..n {
        let row = &mut a[r * n..(r + 1) * n];
        let most = row.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        // What is no number does not get through here either.
        if !(most > 0.0 && most.is_finite()) {
            return false;
        }
        row.iter_mut().for_each(|v| *v /= most);
        b[r] /= most;
    }
    for k in 0..n {
        let size = |r: usize| a[r * n + k].abs();
        let best = (k..n).max_by(|x, y| size(*x).total_cmp(&size(*y)));
        let best = best.unwrap_or(k);
        if !(size(best) > 1e-14 && size(best).is_finite()) {
            return false;
        }
        if best != k {
            (0..n).for_each(|c| a.swap(k * n + c, best * n + c));
            b.swap(k, best);
        }
        for r in k + 1..n {
            let by = a[r * n + k] / a[k * n + k];
            if by != 0.0 {
                (k..n).for_each(|c| a[r * n + c] -= by * a[k * n + c]);
                b[r] -= by * b[k];
            }
        }
    }
    for r in (0..n).rev() {
        let known: f64 = (r + 1..n).map(|c| a[r * n + c] * b[c]).sum();
        b[r] = (b[r] - known) / a[r * n + r];
    }
    b.iter().all(|v| v.is_finite())
}

/// The least change `x` with `slopes x = wanted`, each part of it counted by
/// one over its weight. Equations that say the same twice are allowed.
pub fn least_change(slopes: &[Vec<f64>], weights: &[f64], wanted: &[f64]) -> Option<Vec<f64>> {
    let m = slopes.len();
    // Every row to the size 1, so that what is left of a double one is small.
    let size = |row: &Vec<f64>| {
        let own = row.iter().zip(weights).map(|(v, w)| w * v * v);
        own.sum::<f64>().sqrt()
    };
    let sizes: Vec<f64> = slopes.iter().map(size).collect();
    if sizes.iter().any(|s| !(*s > 0.0 && s.is_finite())) {
        return None;
    }
    let mut a = vec![0.0; m * m];
    for i in 0..m {
        for j in 0..m {
            let both = slopes[i].iter().zip(&slopes[j]).zip(weights);
            let sum: f64 = both.map(|((x, y), w)| x * y * w).sum();
            a[i * m + j] = sum / (sizes[i] * sizes[j]);
        }
        a[i * m + i] += 1e-12;
    }
    let mut b: Vec<f64> = wanted.iter().zip(&sizes).map(|(w, s)| w / s).collect();
    if !eliminate(&mut a, &mut b) {
        return None;
    }
    let one = |c: usize| {
        let sum: f64 = (0..m).map(|r| slopes[r][c] * b[r] / sizes[r]).sum();
        weights[c] * sum
    };
    Some((0..weights.len()).map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_change_is_square_to_what_is_free() {
        // x + y = 2, said twice: 1 and 1; with y four times as easy 0.4, 1.6.
        let slopes = [vec![1.0, 1.0], vec![2.0, 2.0]];
        let x = least_change(&slopes, &[1.0, 1.0], &[2.0, 4.0]).unwrap();
        assert!(x.iter().all(|v| (v - 1.0).abs() < 1e-9), "{x:?}");
        let x = least_change(&slopes[..1], &[1.0, 4.0], &[2.0]).unwrap();
        assert!((x[0] - 0.4).abs() < 1e-9 && (x[1] - 1.6).abs() < 1e-9);
        assert!(!eliminate(&mut [1.0, 1.0, 1.0, 1.0], &mut [1.0, 2.0]));
    }
}
