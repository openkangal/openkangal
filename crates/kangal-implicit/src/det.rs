// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deterministic sine and cosine.
//!
//! `f64::sin` calls the platform's maths library, whose last bits differ
//! between targets (and wasm has its own). The evaluators promise
//! bit-identical results everywhere, so the trigonometry is done here with
//! IEEE operations only (add, multiply, round): a three-part Cody-Waite
//! reduction by π/2 and Taylor polynomials on `[-π/4, π/4]`. Accuracy is a
//! few ulps for arguments up to [`REDUCTION_LIMIT`]; beyond it the reduction
//! loses bits, the result is only held in `[-1, 1]` (still deterministic)
//! and interval bounds give the whole `[-1, 1]`.

/// π/2 in three parts whose products with a quadrant count up to 2^20 are
/// exact (the classic split).
const PIO2_1: f64 = 1.570_796_326_734_125_6;
const PIO2_2: f64 = 6.077_100_506_303_966e-11;
const PIO2_3: f64 = 2.022_266_248_711_166_5e-21;
const TWO_OVER_PI: f64 = std::f64::consts::FRAC_2_PI;

/// The largest `|x|` whose reduction is exact to a few ulps: the quadrant
/// count stays below 2^20, where `n · PIO2_1` is exact.
pub const REDUCTION_LIMIT: f64 = 1.0e6;

/// `x = r + q·π/2` with `|r| ≤ π/4` (a little more after rounding).
fn reduce(x: f64) -> (f64, i64) {
    let n = (x * TWO_OVER_PI).round();
    let r = ((x - n * PIO2_1) - n * PIO2_2) - n * PIO2_3;
    (r, n as i64)
}

/// `sin r` on the reduced range (Taylor to `r^17`).
fn sin_poly(r: f64) -> f64 {
    const C: [f64; 8] = [
        -1.0 / 6.0,
        1.0 / 120.0,
        -1.0 / 5040.0,
        1.0 / 362_880.0,
        -1.0 / 39_916_800.0,
        1.0 / 6_227_020_800.0,
        -1.0 / 1_307_674_368_000.0,
        1.0 / 355_687_428_096_000.0,
    ];
    let r2 = r * r;
    let mut acc = C[7];
    for k in (0..7).rev() {
        acc = C[k] + r2 * acc;
    }
    r + r * r2 * acc
}

/// `cos r` on the reduced range (Taylor to `r^18`).
fn cos_poly(r: f64) -> f64 {
    const C: [f64; 9] = [
        -1.0 / 2.0,
        1.0 / 24.0,
        -1.0 / 720.0,
        1.0 / 40_320.0,
        -1.0 / 3_628_800.0,
        1.0 / 479_001_600.0,
        -1.0 / 87_178_291_200.0,
        1.0 / 20_922_789_888_000.0,
        -1.0 / 6_402_373_705_728_000.0,
    ];
    let r2 = r * r;
    let mut acc = C[8];
    for k in (0..8).rev() {
        acc = C[k] + r2 * acc;
    }
    1.0 + r2 * acc
}

/// Deterministic `sin x`; NaN for non-finite `x`.
pub fn sin(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (r, q) = reduce(x);
    let v = match q.rem_euclid(4) {
        0 => sin_poly(r),
        1 => cos_poly(r),
        2 => -sin_poly(r),
        _ => -cos_poly(r),
    };
    held(x, v)
}

/// Past [`REDUCTION_LIMIT`] the reduced argument can leave the range of the
/// polynomials (far past it, by whole periods): the value is held in
/// `[-1, 1]`, where interval bounds can enclose it.
fn held(x: f64, v: f64) -> f64 {
    if x.abs() > REDUCTION_LIMIT {
        // Far out the polynomial may overflow to NaN: 0 keeps it a number.
        if v.is_nan() {
            0.0
        } else {
            v.clamp(-1.0, 1.0)
        }
    } else {
        v
    }
}

/// Deterministic `cos x`; NaN for non-finite `x`.
pub fn cos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let (r, q) = reduce(x);
    let v = match q.rem_euclid(4) {
        0 => cos_poly(r),
        1 => -sin_poly(r),
        2 => -cos_poly(r),
        _ => sin_poly(r),
    };
    held(x, v)
}

/// Largest error of [`sin`] and [`cos`] for arguments up to
/// [`REDUCTION_LIMIT`], used to widen intervals.
pub const TRIG_ERROR: f64 = 1e-14;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_platform_to_a_few_ulps() {
        let mut x = -1000.0;
        while x < 1000.0 {
            assert!((sin(x) - x.sin()).abs() < 1e-14, "sin {x}");
            assert!((cos(x) - x.cos()).abs() < 1e-14, "cos {x}");
            x += 0.123_456_7;
        }
        assert_eq!(sin(0.0), 0.0);
        assert_eq!(cos(0.0), 1.0);
        assert!(sin(f64::INFINITY).is_nan());
    }
}
