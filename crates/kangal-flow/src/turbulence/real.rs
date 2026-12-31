// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers the formulas of the turbulence are written in: plain ones for the rounds of a flow,
//! and ones that carry their slopes along, for how a result changes with the walls. So both
//! always speak of the same formula (docs/design/adjoint-flow.md, "Turbulence").

use std::ops::{Add, Div, Mul, Neg, Sub};

pub(crate) trait Real:
    Copy
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
    + Add<f64, Output = Self>
    + Sub<f64, Output = Self>
    + Mul<f64, Output = Self>
    + Div<f64, Output = Self>
{
    /// One that does not change.
    fn of(v: f64) -> Self;
    fn v(self) -> f64;
    /// A function of two numbers with its value and its slopes with each.
    fn both(self, o: Self, value: f64, by: [f64; 2]) -> Self;

    /// A function of one number.
    fn chain(self, value: f64, by: f64) -> Self {
        self.both(self, value, [by, 0.0])
    }

    fn sqrt(self) -> Self {
        let v = self.v().sqrt();
        self.chain(v, if v > 0.0 { 0.5 / v } else { 0.0 })
    }

    fn exp(self) -> Self {
        let v = self.v().exp();
        self.chain(v, v)
    }

    fn ln(self) -> Self {
        self.chain(self.v().ln(), 1.0 / self.v())
    }

    fn tanh(self) -> Self {
        let v = self.v().tanh();
        self.chain(v, 1.0 - v * v)
    }

    fn powi(self, n: i32) -> Self {
        self.chain(self.v().powi(n), f64::from(n) * self.v().powi(n - 1))
    }

    fn hypot(self, o: Self) -> Self {
        let v = self.v().hypot(o.v());
        let by = |x: f64| if v > 0.0 { x / v } else { 0.0 };
        self.both(o, v, [by(self.v()), by(o.v())])
    }

    /// The larger one; where both are alike the slope of either would do.
    fn max(self, o: Self) -> Self {
        if o.v() > self.v() {
            o
        } else {
            self
        }
    }

    fn min(self, o: Self) -> Self {
        if o.v() < self.v() {
            o
        } else {
            self
        }
    }

    fn at_least(self, low: f64) -> Self {
        Real::max(self, Self::of(low))
    }

    fn at_most(self, high: f64) -> Self {
        Real::min(self, Self::of(high))
    }
}

impl Real for f64 {
    fn of(v: f64) -> f64 {
        v
    }
    fn v(self) -> f64 {
        self
    }
    fn both(self, _: f64, value: f64, _: [f64; 2]) -> f64 {
        value
    }
}

/// A number with its slopes in `N` others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dual<const N: usize> {
    pub v: f64,
    pub d: [f64; N],
}

impl<const N: usize> Dual<N> {
    /// The number `which` of those the slopes are told in.
    pub fn input(v: f64, which: usize) -> Dual<N> {
        let mut d = [0.0; N];
        d[which] = 1.0;
        Dual { v, d }
    }
}

impl<const N: usize> Real for Dual<N> {
    fn of(v: f64) -> Dual<N> {
        Dual { v, d: [0.0; N] }
    }
    fn v(self) -> f64 {
        self.v
    }
    fn both(self, o: Dual<N>, v: f64, by: [f64; 2]) -> Dual<N> {
        Dual {
            v,
            d: std::array::from_fn(|i| by[0] * self.d[i] + by[1] * o.d[i]),
        }
    }
}

impl<const N: usize> Add for Dual<N> {
    type Output = Dual<N>;
    fn add(self, o: Dual<N>) -> Dual<N> {
        self.both(o, self.v + o.v, [1.0, 1.0])
    }
}
impl<const N: usize> Sub for Dual<N> {
    type Output = Dual<N>;
    fn sub(self, o: Dual<N>) -> Dual<N> {
        self.both(o, self.v - o.v, [1.0, -1.0])
    }
}
impl<const N: usize> Mul for Dual<N> {
    type Output = Dual<N>;
    fn mul(self, o: Dual<N>) -> Dual<N> {
        self.both(o, self.v * o.v, [o.v, self.v])
    }
}
impl<const N: usize> Div for Dual<N> {
    type Output = Dual<N>;
    fn div(self, o: Dual<N>) -> Dual<N> {
        let v = self.v / o.v;
        self.both(o, v, [1.0 / o.v, -v / o.v])
    }
}
impl<const N: usize> Neg for Dual<N> {
    type Output = Dual<N>;
    fn neg(self) -> Dual<N> {
        self.chain(-self.v, -1.0)
    }
}
impl<const N: usize> Add<f64> for Dual<N> {
    type Output = Dual<N>;
    fn add(self, o: f64) -> Dual<N> {
        self.chain(self.v + o, 1.0)
    }
}
impl<const N: usize> Sub<f64> for Dual<N> {
    type Output = Dual<N>;
    fn sub(self, o: f64) -> Dual<N> {
        self.chain(self.v - o, 1.0)
    }
}
impl<const N: usize> Mul<f64> for Dual<N> {
    type Output = Dual<N>;
    fn mul(self, o: f64) -> Dual<N> {
        self.chain(self.v * o, o)
    }
}
impl<const N: usize> Div<f64> for Dual<N> {
    type Output = Dual<N>;
    fn div(self, o: f64) -> Dual<N> {
        self.chain(self.v / o, 1.0 / o)
    }
}
