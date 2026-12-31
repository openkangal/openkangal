// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much a parcel counts at a distance: H. Wendland, Adv. Comput. Math. 4
//! (1995), the function C² in space, and what is left of it beyond a flat
//! wall, in closed form.

use std::f64::consts::PI;

/// Nothing beyond twice `h`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kernel {
    pub h: f64,
    size: f64,
}

impl Kernel {
    pub fn new(h: f64) -> Kernel {
        Kernel {
            h,
            size: 21.0 / (16.0 * PI * h.powi(3)),
        }
    }

    pub fn reach(&self) -> f64 {
        2.0 * self.h
    }

    pub fn value(&self, r: f64) -> f64 {
        let u = (1.0 - 0.5 * r / self.h).max(0.0);
        self.size * (u * u) * (u * u) * (2.0 * r / self.h + 1.0)
    }

    /// Its slope at `r`, divided by `r`: never above 0.
    pub fn slope(&self, r: f64) -> f64 {
        let u = (1.0 - 0.5 * r / self.h).max(0.0);
        -5.0 * self.size * u * u * u / (self.h * self.h)
    }

    /// Its sum over a plane at distance `d`, 1/m, which is also the length of
    /// the sum of its slopes over all beyond the plane.
    pub fn plane(&self, d: f64) -> f64 {
        let u = (1.0 - 0.5 * d / self.h).clamp(0.0, 1.0);
        10.5 / self.h * u.powi(5) * (1.0 - 1.5 * u + 4.0 / 7.0 * u * u)
    }

    /// Its sum over all beyond the plane: a half at the plane itself.
    pub fn beyond(&self, d: f64) -> f64 {
        let u = (1.0 - 0.5 * d / self.h).clamp(0.0, 1.0);
        21.0 * u.powi(6) * (1.0 / 6.0 - 1.5 / 7.0 * u + u * u / 14.0)
    }

    /// [`Kernel::beyond`] by [`Kernel::plane`], within 0.006: how much of the
    /// surroundings is missing beside a flat surface, told by how one-sided
    /// the rest is.
    pub fn missing(&self, plane: f64) -> f64 {
        let x = (plane * self.h / 0.75).min(1.0);
        0.5 * (1.0 - (1.0 - x).sqrt() * (1.0 + 0.2 * x * (1.0 - 0.25 * x))).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The closed forms are the sums of the function itself.
    #[test]
    fn what_lies_beyond_a_wall_is_summed_right() {
        let k = Kernel::new(0.7);
        let value = |r: f64| k.value(r);
        let n = 4000;
        let step = k.reach() / n as f64;
        let mut beyond = 0.0;
        for d in [1.1, 0.7, 0.2, 0.0] {
            let mut plane = 0.0;
            for i in 0..n {
                let r = (i as f64 + 0.5) * step;
                plane += value(r.hypot(d)) * 2.0 * PI * r * step;
            }
            assert!((plane - k.plane(d)).abs() < 1e-4 * k.plane(0.0));
            let slope = (value(d + 1e-4) - value((d - 1e-4f64).abs())) / 2e-4;
            assert!((slope - k.slope(d) * d).abs() < 1e-3);
        }
        for i in 0..n {
            beyond += k.plane((i as f64 + 0.5) * step) * step;
        }
        assert!((beyond - 0.5).abs() < 1e-4 && (k.beyond(0.0) - 0.5).abs() < 1e-12);
        let part = (k.beyond(0.3) - k.beyond(0.3 + 1e-5)) / 1e-5;
        assert!((part - k.plane(0.3)).abs() < 1e-3);
        for i in 0..=140 {
            let d = 0.01 * f64::from(i);
            assert!((k.missing(k.plane(d)) - k.beyond(d)).abs() < 0.006, "{d}");
        }
        assert_eq!(k.beyond(2.0) + k.plane(2.0) + k.slope(2.0), 0.0);
    }
}
