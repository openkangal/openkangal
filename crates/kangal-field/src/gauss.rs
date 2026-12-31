// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places and shares of Gauss's rule for any count.

/// Place and share of each of `count` points on -1..1, rising.
pub fn gauss(count: usize) -> Vec<[f64; 2]> {
    let one = |i: usize| {
        // Newton on the Legendre polynomial from the usual first guess.
        let mut x = -(std::f64::consts::PI * (i as f64 + 0.75) / (count as f64 + 0.5)).cos();
        let mut slope = 1.0;
        for _ in 0..50 {
            let (mut before, mut own) = (1.0, x);
            for n in 2..=count {
                let n = n as f64;
                (before, own) = (own, ((2.0 * n - 1.0) * x * own - (n - 1.0) * before) / n);
            }
            slope = count as f64 * (x * own - before) / (x * x - 1.0);
            let step = own / slope;
            x -= step;
            if step.abs() < 1e-15 {
                break;
            }
        }
        [x, 2.0 / ((1.0 - x * x) * slope * slope)]
    };
    (0..count).map(one).collect()
}
