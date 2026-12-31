// SPDX-License-Identifier: AGPL-3.0-or-later
//! A counted share and between which bounds it lies: the exact ones of Clopper
//! and Pearson 1934, which hold in 95 of 100 cases or more.

/// Parts beyond each bound.
const BEYOND: f64 = 0.025;

/// The logarithm of the gamma function (Lanczos 1964, g = 7, nine terms).
fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    let x = x - 1.0;
    let t = x + 7.5;
    let sum = (1..9).fold(G[0], |s, n| s + G[n] / (x + n as f64));
    0.5 * (2.0 * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + sum.ln()
}

/// The incomplete beta function `I_x(a, b)`, by its continued fraction
/// (Abramowitz and Stegun 26.5.8) in the way of Lentz.
pub(crate) fn beta(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - beta(1.0 - x, b, a);
    }
    let front = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (-x).ln_1p();
    let away = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let mut c = 1.0;
    let mut d = 1.0 / away(1.0 - (a + b) * x / (a + 1.0));
    let mut f = d;
    for m in 1..10_000 {
        let m = f64::from(m);
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        let before = f;
        for own in [even, odd] {
            d = 1.0 / away(1.0 + own * d);
            c = away(1.0 + own / c);
            f *= c * d;
        }
        if (f - before).abs() < 1e-14 * f.abs() {
            break;
        }
    }
    front.exp() * f / a
}

/// The place where the rising `f` reaches `wanted`, from 0 to 1.
fn reached(wanted: f64, f: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..100 {
        let middle = 0.5 * (low + high);
        match f(middle) < wanted {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}

/// Within so many spreads lie 95 of 100 means of a few normal numbers, of which
/// `free` are left over (Student 1908).
pub(crate) fn within_95(free: usize) -> f64 {
    let v = free.max(1) as f64;
    // I of v / (v + t²) is what lies farther out.
    let part = reached(2.0 * BEYOND, |x| beta(x, 0.5 * v, 0.5));
    (v * (1.0 - part) / part).sqrt()
}

/// The bounds of the share when `hits` of `count` were counted.
pub(super) fn bounds(hits: usize, count: usize) -> [f64; 2] {
    let (k, n) = (hits as f64, count as f64);
    let low = match hits {
        0 => 0.0,
        _ => reached(BEYOND, |x| beta(x, k, n - k + 1.0)),
    };
    let high = match hits < count {
        true => reached(1.0 - BEYOND, |x| beta(x, k + 1.0, n - k)),
        false => 1.0,
    };
    [low, high]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_beta_function() {
        // Closed: I_x(1, b) = 1 - (1 - x)^b and I_x(2, 2) = x² (3 - 2x).
        assert!((beta(0.2, 1.0, 5.0) - (1.0 - 0.8f64.powi(5))).abs() < 1e-12);
        assert!((beta(0.7, 2.0, 2.0) - 0.49 * 1.6).abs() < 1e-12);
        // From the tables of Student: 12.706, 2.306 and 1.984.
        for (free, known) in [(1, 12.706), (8, 2.306), (100, 1.984)] {
            assert!((within_95(free) - known).abs() < 1e-3, "{free}");
        }
    }

    #[test]
    fn the_exact_bounds() {
        // None of n: 1 - 0.025^(1/n) in closed form.
        let [low, high] = bounds(0, 100);
        assert!(low == 0.0 && (high - (1.0 - 0.025f64.powf(0.01))).abs() < 1e-9);
        let [low, high] = bounds(100, 100);
        assert!(high == 1.0 && (low - 0.025f64.powf(0.01)).abs() < 1e-9);
        let [low, high] = bounds(5, 100);
        assert!(low < 0.05 && high > 0.05 && low > 0.0);
    }
}
