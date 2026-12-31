// SPDX-License-Identifier: AGPL-3.0-or-later
//! Complex numbers: an amplitude with its phase.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const ZERO: Complex = Complex { re: 0.0, im: 0.0 };
    pub const ONE: Complex = Complex { re: 1.0, im: 0.0 };
    pub const I: Complex = Complex { re: 0.0, im: 1.0 };

    pub const fn new(re: f64, im: f64) -> Complex {
        Complex { re, im }
    }

    /// Length 1 at `angle`.
    pub fn turned(angle: f64) -> Complex {
        Complex::new(angle.cos(), angle.sin())
    }

    pub fn amplitude(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// In `(-pi, pi]`; negative: behind the load.
    pub fn phase(self) -> f64 {
        self.im.atan2(self.re)
    }

    /// Mirrored at the real axis.
    pub fn conjugate(self) -> Complex {
        Complex::new(self.re, -self.im)
    }

    /// e to this power.
    pub fn exp(self) -> Complex {
        Complex::turned(self.im) * self.re.exp()
    }

    /// The root whose imaginary part is not negative; of two real ones the
    /// positive one.
    pub fn root(self) -> Complex {
        let size = self.amplitude();
        let re = (0.5 * (size + self.re)).max(0.0).sqrt();
        let im = (0.5 * (size - self.re)).max(0.0).sqrt();
        Complex::new(if self.im < 0.0 { -re } else { re }, im)
    }

    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }

    /// The real part of `self` times the conjugate of `other`.
    pub fn along(self, other: Complex) -> f64 {
        self.re * other.re + self.im * other.im
    }
}

impl From<f64> for Complex {
    fn from(re: f64) -> Complex {
        Complex::new(re, 0.0)
    }
}

impl Add for Complex {
    type Output = Complex;
    fn add(self, o: Complex) -> Complex {
        Complex::new(self.re + o.re, self.im + o.im)
    }
}

impl Sub for Complex {
    type Output = Complex;
    fn sub(self, o: Complex) -> Complex {
        Complex::new(self.re - o.re, self.im - o.im)
    }
}

impl Neg for Complex {
    type Output = Complex;
    fn neg(self) -> Complex {
        Complex::new(-self.re, -self.im)
    }
}

impl AddAssign for Complex {
    fn add_assign(&mut self, o: Complex) {
        *self = *self + o;
    }
}

impl Mul for Complex {
    type Output = Complex;
    fn mul(self, o: Complex) -> Complex {
        Complex::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
}

impl Mul<f64> for Complex {
    type Output = Complex;
    fn mul(self, s: f64) -> Complex {
        Complex::new(self.re * s, self.im * s)
    }
}

impl Div for Complex {
    type Output = Complex;
    fn div(self, o: Complex) -> Complex {
        let square = o.along(o);
        Complex::new(self.along(o), self.im * o.re - self.re * o.im) * (1.0 / square)
    }
}
