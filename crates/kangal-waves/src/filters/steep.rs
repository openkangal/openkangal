// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the prototypes that are not simple ladders have their poles, their
//! zeros and the frequencies at which nothing comes back.
//!
//! * Ripples below and above the edge (W. Cauer): Jacobi's functions by
//!   halving, S. J. Orfanidis, Lecture Notes on Elliptic Filter Design, 2006.
//! * Flat below and rippled above: Chebyshev's polynomials turned inside out.
//! * The flattest delay (W. E. Thomson, Proc. IEE 96 (1949) 487).

use super::poly;
use crate::vector::{J, ONE};
use faer::c64;
use std::f64::consts::{FRAC_PI_2, PI};

/// `S21 = P / E`, `S11 = F / E`, all in `s` with an edge at 1.
#[derive(Clone, Debug)]
pub(super) struct Shape {
    pub(super) e: Vec<c64>,
    pub(super) f: Vec<c64>,
    pub(super) p: Vec<c64>,
    /// Where nothing goes through, above the edge.
    pub(super) zeros: Vec<f64>,
}

impl Shape {
    /// From the poles; `zeros` where nothing goes through, `even` where
    /// nothing comes back above 0, all with their mirror images. As many at
    /// rest as are left.
    fn of(poles: &[c64], zeros: Vec<f64>, even: &[f64]) -> Shape {
        let on_axis =
            |all: &[f64]| -> Vec<c64> { all.iter().flat_map(|w| [J * *w, -J * *w]).collect() };
        let e = poly::of_roots(poles);
        let mut back = on_axis(even);
        back.resize(poles.len(), c64::new(0.0, 0.0));
        let p = poly::of_roots(&on_axis(&zeros));
        let by = e[0] / p[0];
        Shape {
            f: poly::of_roots(&back),
            p: p.iter().map(|c| c * by).collect(),
            e,
            zeros,
        }
    }

    /// What is held back over what goes through.
    pub(super) fn ratio(&self, x: f64) -> f64 {
        let s = J * x;
        poly::value(&self.f, s).norm_sqr() / poly::value(&self.p, s).norm_sqr()
    }
}

/// The part of the energy that is held back over what goes through, less.
fn ripple(db: f64) -> f64 {
    (10f64.powf(0.1 * db) - 1.0).sqrt()
}

fn halved(k: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut k = k;
    while k > 1e-15 {
        k = (k / (1.0 + ((1.0 - k) * (1.0 + k)).sqrt())).powi(2);
        out.push(k);
    }
    out
}

fn up(start: c64, k: f64) -> c64 {
    let back = halved(k).into_iter().rev();
    back.fold(start, |w, v| w * (1.0 + v) / (ONE + w * w * v))
}

/// Jacobi's functions, `u` in quarters of a period.
fn sn(u: c64, k: f64) -> c64 {
    up((u * FRAC_PI_2).sin(), k)
}

fn cd(u: c64, k: f64) -> c64 {
    up((u * FRAC_PI_2).cos(), k)
}

/// The `u` with `sn(u, k) = w`.
fn asn(w: c64, k: f64) -> c64 {
    let (mut w, mut old) = (w, k);
    for v in halved(k) {
        let root = (ONE - w * w * (old * old)).sqrt();
        w = w * 2.0 / ((ONE + root) * (1.0 + v));
        old = v;
    }
    w.asin() / FRAC_PI_2
}

fn places(order: usize) -> Vec<f64> {
    let n = order as f64;
    let each = 1..=order / 2;
    each.map(|i| (2 * i - 1) as f64 / n).collect()
}

/// Ripples of `below` dB up to the edge; at least `held` dB from `1 / k` times it on, with
/// the `k` of [`selectivity`]. `order` odd.
pub(super) fn both_ripple(order: usize, below: f64, held: f64) -> Shape {
    let k1 = ripple(below) / ripple(held);
    let k = selectivity(order, k1);
    let u = places(order);
    let real = |v: f64| c64::new(v, 0.0);
    let v0 = -J * asn(J / ripple(below), k1) / order as f64;
    let mut poles = Vec::with_capacity(order);
    for u in &u {
        let p = J * cd(real(*u) - J * v0, k);
        poles.extend([p, p.conj()]);
    }
    poles.push(real((J * sn(J * v0, k)).re));
    let even: Vec<f64> = u.iter().map(|u| cd(real(*u), k).re).collect();
    let zeros = even.iter().map(|c| 1.0 / (k * c)).collect();
    Shape::of(&poles, zeros, &even)
}

fn selectivity(order: usize, k1: f64) -> f64 {
    let other = ((1.0 - k1) * (1.0 + k1)).sqrt();
    let each = places(order).into_iter();
    let product: f64 = each
        .map(|u| sn(c64::new(u, 0.0), other).re.powi(4))
        .product();
    let turned = other.powi(order as i32) * product;
    ((1.0 - turned) * (1.0 + turned)).sqrt()
}

/// Where the stop band of [`both_ripple`] begins, over the edge.
#[cfg(test)]
fn stops_at(order: usize, below: f64, held: f64) -> f64 {
    1.0 / selectivity(order, ripple(below) / ripple(held))
}

/// Flat up to the edge, where it is 3 dB down, and then no less than `held`
/// dB, more than 3. `order` odd.
pub(super) fn flat_then_ripple(order: usize, held: f64) -> Shape {
    let n = order as f64;
    let least = ripple(held);
    // The stop band over the edge.
    let stop = (least.acosh() / n).cosh();
    let a = least.asinh() / n;
    let mut poles = Vec::with_capacity(order);
    for i in 1..=order {
        let turn = (2 * i - 1) as f64 * PI / (2.0 * n);
        let first = c64::new(-a.sinh() * turn.sin(), a.cosh() * turn.cos());
        poles.push(ONE * stop / first);
    }
    let zeros = places(order).into_iter();
    let zeros = zeros.map(|u| stop / (u * FRAC_PI_2).cos()).collect();
    Shape::of(&poles, zeros, &[])
}

/// The flattest delay, 3 dB down at the edge.
pub(super) fn flat_delay(order: usize) -> Shape {
    // The numbers of the polynomial from the highest down.
    let mut numbers = vec![1.0f64; order + 1];
    for k in (0..order).rev() {
        let (n, k1) = (order as f64, k as f64);
        numbers[k] = numbers[k + 1] * (2.0 * n - k1) * (k1 + 1.0) / (2.0 * (n - k1));
    }
    let size = |w: f64| {
        let all: Vec<c64> = numbers.iter().map(|v| c64::new(*v, 0.0)).collect();
        poly::value(&all, J * w).norm_sqr() / (numbers[0] * numbers[0])
    };
    let (mut lo, mut hi) = (0.0, 20.0);
    for _ in 0..200 {
        let m = 0.5 * (lo + hi);
        if size(m) < 2.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    let edge = 0.5 * (lo + hi);
    // With the edge at 1 and the highest number 1.
    let scaled = numbers.iter().enumerate();
    let e: Vec<c64> = scaled
        .map(|(k, v)| c64::new(v * edge.powi(k as i32 - order as i32), 0.0))
        .collect();
    // What comes back: |F|² = |E|² - E(0)² in x = s², the root at 0 taken off.
    let mirrored: Vec<c64> = (e.iter().enumerate())
        .map(|(k, c)| if k % 2 == 0 { *c } else { -*c })
        .collect();
    let square = poly::times(&e, &mirrored);
    let in_x: Vec<c64> = square.iter().step_by(2).skip(1).copied().collect();
    let mut back = vec![c64::new(0.0, 0.0)];
    back.extend(poly::roots(&in_x).iter().map(|x| {
        let r = x.sqrt();
        if r.re > 0.0 {
            -r
        } else {
            r
        }
    }));
    Shape {
        f: poly::of_roots(&back),
        p: vec![e[0]],
        e,
        zeros: Vec::new(),
    }
}

/// The delay at the edge over that at rest, of the poles of a shape.
#[cfg(test)]
fn delay(e: &[c64], w: f64) -> f64 {
    let s = J * w;
    (poly::value(&poly::slope(e), s) / poly::value(e, s)).re
}

/// The quarter period of [`sn`].
#[cfg(test)]
fn quarter(k: f64) -> f64 {
    crate::lines::elliptic(((1.0 - k) * (1.0 + k)).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(s: &Shape, x: f64) -> f64 {
        10.0 * (1.0 + s.ratio(x)).log10()
    }

    /// sn(u) = u for a small u times the quarter period, and 1 at its end.
    #[test]
    fn jacobis_functions() {
        let k = 0.8;
        let small = sn(c64::new(1e-6, 0.0), k).re;
        assert!((small / (1e-6 * quarter(k)) - 1.0).abs() < 1e-9);
        assert!((sn(ONE, k).re - 1.0).abs() < 1e-14);
        let back = asn(sn(c64::new(0.3, 0.2), k), k);
        assert!((back - c64::new(0.3, 0.2)).norm() < 1e-12);
    }

    #[test]
    fn the_steepest_answer() {
        let s = both_ripple(5, 0.1, 40.0);
        let stop = stops_at(5, 0.1, 40.0);
        assert!((stop - 1.417618).abs() < 1e-5, "{stop}");
        let mut zeros = s.zeros.clone();
        zeros.sort_by(f64::total_cmp);
        assert!((zeros[0] - 1.469094).abs() < 1e-5 && (zeros[1] - 2.172663).abs() < 1e-5);
        let below = (0..=500).map(|i| held(&s, f64::from(i) / 500.0));
        assert!((below.fold(0.0, kangal_field::larger) - 0.1).abs() < 1e-6);
        let above = (0..=2000).map(|i| held(&s, stop + f64::from(i) * 5e-3));
        let least = above.fold(f64::MAX, f64::min);
        assert!((least - 40.0).abs() < 1e-3, "{least}");
        // It does by its poles what it does by what comes back.
        let x = J * 0.7;
        let e = poly::value(&s.e, x).norm_sqr() / poly::value(&s.p, x).norm_sqr();
        assert!((e - 1.0 - s.ratio(0.7)).abs() < 1e-10);
    }

    #[test]
    fn flat_below_and_rippled_above() {
        let s = flat_then_ripple(5, 40.0);
        assert!((held(&s, 1.0) - 3.0103).abs() < 1e-4);
        assert!(held(&s, 0.5) < 0.01);
        let x = J * 1.3;
        let e = poly::value(&s.e, x).norm_sqr() / poly::value(&s.p, x).norm_sqr();
        assert!((e / (1.0 + s.ratio(1.3)) - 1.0).abs() < 1e-9);
        let stop = (ripple(40.0).acosh() / 5.0).cosh();
        let above = (0..=2000).map(|i| held(&s, stop + f64::from(i) * 5e-3));
        assert!((above.fold(f64::MAX, f64::min) - 40.0).abs() < 1e-3);
    }

    #[test]
    fn the_flattest_delay() {
        let s = flat_delay(4);
        assert!((held(&s, 1.0) - 3.0103).abs() < 1e-4);
        let mut poles = poly::roots(&s.e);
        poles.sort_by(|a, b| a.re.total_cmp(&b.re));
        assert!((poles[0].re + 1.370068).abs() < 1e-5 && (poles[2].re + 0.995209).abs() < 1e-5);
        let kept = delay(&s.e, 1.0) / delay(&s.e, 0.0);
        assert!((kept - 0.98192).abs() < 1e-4, "{kept}");
    }
}
