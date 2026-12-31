// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conservative interval arithmetic.
//!
//! Rust has no directed rounding, so every operation that rounds widens its
//! result by one ulp on each side (the basic operations are correctly
//! rounded, so one ulp is enough); sine and cosine, computed by our own
//! polynomials, widen by [`det::TRIG_ERROR`]. The result always holds every
//! value the point evaluator can return for arguments in the inputs.

use crate::det;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A closed interval `[lo, hi]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    pub lo: f64,
    pub hi: f64,
}

/// The next representable value above `x`.
fn next_up(x: f64) -> f64 {
    if x.is_nan() || x == f64::INFINITY {
        return x;
    }
    if x == 0.0 {
        return f64::from_bits(1);
    }
    let b = x.to_bits();
    f64::from_bits(if x > 0.0 { b + 1 } else { b - 1 })
}

/// The next representable value below `x`.
fn next_down(x: f64) -> f64 {
    -next_up(-x)
}

/// `x * y` with `0 · ∞ = 0`.
fn mul0(x: f64, y: f64) -> f64 {
    if x == 0.0 || y == 0.0 {
        0.0
    } else {
        x * y
    }
}

impl Interval {
    pub const EVERYTHING: Interval = Interval {
        lo: f64::NEG_INFINITY,
        hi: f64::INFINITY,
    };

    /// `[lo, hi]`; a NaN end becomes infinite (the interval holds anything).
    pub fn new(lo: f64, hi: f64) -> Interval {
        Interval {
            lo: if lo.is_nan() { f64::NEG_INFINITY } else { lo },
            hi: if hi.is_nan() { f64::INFINITY } else { hi },
        }
    }

    pub fn point(x: f64) -> Interval {
        Interval::new(x, x)
    }

    /// Widened by one ulp on each side.
    fn rounded(lo: f64, hi: f64) -> Interval {
        Interval::new(next_down(lo), next_up(hi))
    }

    pub fn contains(&self, x: f64) -> bool {
        self.lo <= x && x <= self.hi
    }

    pub fn width(&self) -> f64 {
        self.hi - self.lo
    }

    pub fn neg(self) -> Interval {
        Interval::new(-self.hi, -self.lo)
    }

    pub fn abs(self) -> Interval {
        if self.lo >= 0.0 {
            self
        } else if self.hi <= 0.0 {
            self.neg()
        } else {
            Interval::new(0.0, (-self.lo).max(self.hi))
        }
    }

    pub fn square(self) -> Interval {
        let a = self.abs();
        let r = Interval::rounded(a.lo * a.lo, a.hi * a.hi);
        Interval::new(r.lo.max(0.0), r.hi)
    }

    /// Square root of the non-negative part (the point evaluator computes
    /// `sqrt(max(x, 0))`).
    pub fn sqrt(self) -> Interval {
        let r = Interval::rounded(self.lo.max(0.0).sqrt(), self.hi.max(0.0).sqrt());
        Interval::new(r.lo.max(0.0), r.hi)
    }

    pub fn add(self, o: Interval) -> Interval {
        Interval::rounded(self.lo + o.lo, self.hi + o.hi)
    }

    pub fn sub(self, o: Interval) -> Interval {
        Interval::rounded(self.lo - o.hi, self.hi - o.lo)
    }

    pub fn mul(self, o: Interval) -> Interval {
        let p = [
            mul0(self.lo, o.lo),
            mul0(self.lo, o.hi),
            mul0(self.hi, o.lo),
            mul0(self.hi, o.hi),
        ];
        let lo = p.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = p.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Interval::rounded(lo, hi)
    }

    pub fn min(self, o: Interval) -> Interval {
        Interval::new(self.lo.min(o.lo), self.hi.min(o.hi))
    }

    pub fn max(self, o: Interval) -> Interval {
        Interval::new(self.lo.max(o.lo), self.hi.max(o.hi))
    }

    /// `1 / max(x, RECIP_FLOOR)`, decreasing in `x`.
    pub fn recip_pos(self) -> Interval {
        let f = crate::tape::RECIP_FLOOR;
        Interval::rounded(1.0 / self.hi.max(f), 1.0 / self.lo.max(f))
    }

    /// `floor(x)` (exact: no rounding).
    pub fn floor(self) -> Interval {
        Interval::new(self.lo.floor(), self.hi.floor())
    }

    /// Sine, from the extrema inside the interval and its ends.
    pub fn sin(self) -> Interval {
        trig(self, det::sin, FRAC_PI_2)
    }

    /// Cosine, from the extrema inside the interval and its ends.
    pub fn cos(self) -> Interval {
        trig(self, det::cos, 0.0)
    }
}

/// A sine-like function `f` with its maximum at `peak + 2kπ` and minimum at
/// `peak + π + 2kπ`.
fn trig(x: Interval, f: fn(f64) -> f64, peak: f64) -> Interval {
    // Past the reduction limit the point values are not the sine of the
    // argument to the error the margin allows: only `[-1, 1]` is sure.
    if !(x.lo.is_finite() && x.hi.is_finite())
        || x.width() >= TAU
        || x.lo.abs().max(x.hi.abs()) > det::REDUCTION_LIMIT
    {
        return Interval::new(-1.0, 1.0);
    }
    // Whether `at + 2kπ` lies in the interval for some k (a little
    // generously: including an extremum too many is safe).
    let has = |at: f64| {
        let k = ((x.lo - at) / TAU).ceil();
        at + k * TAU <= x.hi + 1e-9 * (1.0 + x.hi.abs()) || at + (k - 1.0) * TAU >= x.lo - 1e-9
    };
    let (a, b) = (f(x.lo), f(x.hi));
    let mut lo = a.min(b) - det::TRIG_ERROR;
    let mut hi = a.max(b) + det::TRIG_ERROR;
    if has(peak) {
        hi = 1.0;
    }
    if has(peak + PI) {
        lo = -1.0;
    }
    Interval::new(lo.max(-1.0), hi.min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trig_encloses_samples() {
        let mut s = 3u64;
        let mut r = || {
            s = s
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (s >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..2000 {
            let a = r() * 40.0 - 20.0;
            let b = a + r() * 4.0;
            let iv = Interval::new(a, b);
            let (si, ci) = (iv.sin(), iv.cos());
            for k in 0..=20 {
                let t = a + (b - a) * k as f64 / 20.0;
                assert!(si.contains(det::sin(t)), "sin [{a}, {b}] at {t}");
                assert!(ci.contains(det::cos(t)), "cos [{a}, {b}] at {t}");
            }
        }
    }

    // Past about 1e6 the reduction loses bits, so a fixed margin of 1e-14 does
    // not hold the point values (far out, they leave [-1, 1]).
    #[test]
    fn trig_stays_conservative_for_large_arguments() {
        for base in [2.0e6, 1.0e9, 1.0e12, 1.0e15, 1.0e17, 1.0e300] {
            for a in [base, -base, base * 1.234_567] {
                // A thousand ulps wide, sampled at every ulp step.
                let mut t = a;
                let mut b = a;
                for _ in 0..1000 {
                    b = next_up(b);
                }
                let iv = Interval::new(a, b);
                let (si, ci) = (iv.sin(), iv.cos());
                while t <= b {
                    let (s, c) = (det::sin(t), det::cos(t));
                    assert!(si.contains(s), "sin [{a}, {b}] at {t}: {s}");
                    assert!(ci.contains(c), "cos [{a}, {b}] at {t}: {c}");
                    assert!(s.abs() <= 1.0 && c.abs() <= 1.0, "{t}: {s} {c}");
                    t = next_up(t);
                }
            }
        }
        // Inside the limit the bound is still tight.
        let iv = Interval::new(1000.0, 1000.001).sin();
        assert!(iv.width() < 0.01, "{iv:?}");
    }
}
