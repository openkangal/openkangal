// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lowest place of a function of a few numbers without its slopes
//! (Nelder and Mead 1965), for the numbers a law does not take linearly.

/// Goes down from `start`; the first steps are `step`. A value that is not
/// finite is a place that cannot be.
pub fn lowest(start: &[f64], step: &[f64], f: impl Fn(&[f64]) -> f64) -> (Vec<f64>, f64) {
    const ROUNDS: usize = 600;
    let value = |x: &[f64]| {
        let v = f(x);
        if v.is_finite() {
            v
        } else {
            f64::INFINITY
        }
    };
    let n = start.len();
    let mut corners: Vec<(Vec<f64>, f64)> = Vec::with_capacity(n + 1);
    corners.push((start.to_vec(), value(start)));
    for k in 0..n {
        let mut x = start.to_vec();
        x[k] += step[k];
        let v = value(&x);
        corners.push((x, v));
    }
    for _ in 0..ROUNDS {
        corners.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (best, worst) = (corners[0].1, corners[n].1);
        if worst - best <= 1e-14 * best.abs() + f64::MIN_POSITIVE {
            break;
        }
        let middle: Vec<f64> = (0..n)
            .map(|k| corners[..n].iter().map(|c| c.0[k]).sum::<f64>() / n as f64)
            .collect();
        let along = |by: f64| -> (Vec<f64>, f64) {
            let x: Vec<f64> = (middle.iter().zip(&corners[n].0))
                .map(|(m, w)| m + by * (w - m))
                .collect();
            let v = value(&x);
            (x, v)
        };
        let turned = along(-1.0);
        let next = if turned.1 < best {
            let far = along(-2.0);
            if far.1 < turned.1 {
                far
            } else {
                turned
            }
        } else if turned.1 < corners[n - 1].1 {
            turned
        } else {
            let near = along(if turned.1 < worst { -0.5 } else { 0.5 });
            if near.1 < worst.min(turned.1) {
                near
            } else {
                // Everything closes in on the best corner.
                let first = corners[0].0.clone();
                for c in corners.iter_mut().skip(1) {
                    for (x, b) in c.0.iter_mut().zip(&first) {
                        *x = 0.5 * (*x + b);
                    }
                    c.1 = value(&c.0);
                }
                continue;
            }
        };
        corners[n] = next;
    }
    corners.sort_by(|a, b| a.1.total_cmp(&b.1));
    corners.swap_remove(0)
}
