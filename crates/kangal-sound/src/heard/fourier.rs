// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fast Fourier transform for lengths that are powers of two (J. W.
//! Cooley and J. W. Tukey, Math. Comput. 19 (1965) 297).

use kangal_linsolve::c64;
use std::f64::consts::TAU;

/// The transform with `e^(-j ...)`, or back with `e^(+j ...)` and divided by
/// the length. The length must be a power of two.
pub(super) fn transform(x: &mut [c64], back: bool) {
    let n = x.len();
    assert!(n.is_power_of_two(), "a length of {n}");
    if n == 1 {
        return;
    }
    let shift = usize::BITS - n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> shift;
        if i < j {
            x.swap(i, j);
        }
    }
    let sign = if back { TAU } else { -TAU };
    let turns: Vec<c64> = (0..n / 2)
        .map(|k| c64::from_polar(1.0, sign * k as f64 / n as f64))
        .collect();
    let mut half = 1;
    while half < n {
        let step = n / (2 * half);
        for pair in x.chunks_exact_mut(2 * half) {
            let (low, high) = pair.split_at_mut(half);
            for ((l, h), k) in low.iter_mut().zip(high).zip((0..).step_by(step)) {
                let by = *h * turns[k];
                *h = *l - by;
                *l += by;
            }
        }
        half *= 2;
    }
    if back {
        x.iter_mut().for_each(|v| *v /= n as f64);
    }
}

/// The transform of real values with zeros behind up to `length`.
pub(super) fn of_real(values: &[f64], length: usize) -> Vec<c64> {
    let own = values.iter().map(|v| c64::new(*v, 0.0));
    let mut out: Vec<c64> = own
        .chain(std::iter::repeat(c64::default()))
        .take(length)
        .collect();
    transform(&mut out, false);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_is_one_line_and_comes_back() {
        let n = 64;
        let wave: Vec<f64> = (0..n)
            .map(|i| (TAU * 5.0 * i as f64 / 64.0).cos())
            .collect();
        let mut x = of_real(&wave, n);
        for (k, v) in x.iter().enumerate() {
            let known = if k == 5 || k == 59 { 32.0 } else { 0.0 };
            assert!((v - c64::new(known, 0.0)).norm() < 1e-12, "{k}: {v}");
        }
        transform(&mut x, true);
        for (x, w) in x.iter().zip(&wave) {
            assert!((x - c64::new(*w, 0.0)).norm() < 1e-14);
        }
    }
}
