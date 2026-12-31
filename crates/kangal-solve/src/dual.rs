// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forward-mode dual numbers over a few unknowns: the residuals of the
//! conic equations (ellipses, docs/design/sketch-ellipse.md) are written
//! once in plain arithmetic and their gradients come out exact, by the
//! chain rule carried along each operation (automatic differentiation, not
//! finite differences).

use crate::ParamId;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// The most unknowns one residual reads.
pub(crate) const N: usize = 12;

/// A value and its partial derivatives with respect to the seeded unknowns.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dual {
    pub v: f64,
    pub g: [f64; N],
}

impl Dual {
    pub fn constant(v: f64) -> Dual {
        Dual { v, g: [0.0; N] }
    }

    /// The unknown number `i` of the residual, at value `v`.
    pub fn var(v: f64, i: usize) -> Dual {
        let mut g = [0.0; N];
        g[i] = 1.0;
        Dual { v, g }
    }

    fn map(self, v: f64, d: f64) -> Dual {
        let mut g = self.g;
        g.iter_mut().for_each(|x| *x *= d);
        Dual { v, g }
    }

    pub fn sqrt(self) -> Dual {
        let r = self.v.max(0.0).sqrt();
        self.map(r, if r > 1e-300 { 0.5 / r } else { 0.0 })
    }

    /// `atan2(self, x)`; the gradient is zero where both vanish.
    pub fn atan2(self, x: Dual) -> Dual {
        let n = self.v * self.v + x.v * x.v;
        let mut g = [0.0; N];
        if n > 1e-300 {
            for (k, gk) in g.iter_mut().enumerate() {
                *gk = (x.v * self.g[k] - self.v * x.g[k]) / n;
            }
        }
        Dual {
            v: self.v.atan2(x.v),
            g,
        }
    }

    /// The gradient as solver entries, unknown `i` being `ids[i]`.
    pub fn entries(&self, ids: &[ParamId]) -> Vec<(ParamId, f64)> {
        ids.iter().zip(self.g).map(|(p, d)| (*p, d)).collect()
    }
}

impl Add for Dual {
    type Output = Dual;
    fn add(mut self, o: Dual) -> Dual {
        self.v += o.v;
        self.g.iter_mut().zip(o.g).for_each(|(a, b)| *a += b);
        self
    }
}

impl Sub for Dual {
    type Output = Dual;
    fn sub(self, o: Dual) -> Dual {
        self + -o
    }
}

impl Neg for Dual {
    type Output = Dual;
    fn neg(self) -> Dual {
        self.map(-self.v, -1.0)
    }
}

impl Mul for Dual {
    type Output = Dual;
    fn mul(self, o: Dual) -> Dual {
        let mut g = [0.0; N];
        for (k, gk) in g.iter_mut().enumerate() {
            *gk = self.g[k] * o.v + self.v * o.g[k];
        }
        Dual { v: self.v * o.v, g }
    }
}

impl Mul<f64> for Dual {
    type Output = Dual;
    fn mul(self, k: f64) -> Dual {
        self.map(self.v * k, k)
    }
}

impl Div for Dual {
    type Output = Dual;
    fn div(self, o: Dual) -> Dual {
        let d = if o.v.abs() < 1e-300 {
            1e-300_f64.copysign(o.v)
        } else {
            o.v
        };
        let mut g = [0.0; N];
        for (k, gk) in g.iter_mut().enumerate() {
            *gk = (self.g[k] * d - self.v * o.g[k]) / (d * d);
        }
        Dual { v: self.v / d, g }
    }
}

/// A 2D vector of duals.
#[derive(Clone, Copy, Debug)]
pub(crate) struct V2 {
    pub x: Dual,
    pub y: Dual,
}

impl V2 {
    pub fn sub(self, o: V2) -> V2 {
        V2 {
            x: self.x - o.x,
            y: self.y - o.y,
        }
    }

    pub fn dot(self, o: V2) -> Dual {
        self.x * o.x + self.y * o.y
    }

    /// `self × o` (z of the cross product).
    pub fn cross(self, o: V2) -> Dual {
        self.x * o.y - self.y * o.x
    }

    /// Turned a quarter counter-clockwise.
    pub fn perp(self) -> V2 {
        V2 {
            x: -self.y,
            y: self.x,
        }
    }

    pub fn scale(self, k: Dual) -> V2 {
        V2 {
            x: self.x * k,
            y: self.y * k,
        }
    }

    pub fn add(self, o: V2) -> V2 {
        V2 {
            x: self.x + o.x,
            y: self.y + o.y,
        }
    }

    pub fn length(self) -> Dual {
        self.dot(self).sqrt()
    }
}

/// Seeds the residual's unknowns from `x`: each id in `ids` becomes the
/// variable of its index.
pub(crate) struct Seed<'a> {
    pub x: &'a [f64],
    pub ids: Vec<ParamId>,
}

impl<'a> Seed<'a> {
    pub fn new(x: &'a [f64]) -> Seed<'a> {
        Seed { x, ids: Vec::new() }
    }

    pub fn scalar(&mut self, p: ParamId) -> Dual {
        let i = self.ids.len();
        debug_assert!(i < N, "too many unknowns for one residual");
        self.ids.push(p);
        Dual::var(self.x[p.0], i)
    }

    pub fn point(&mut self, p: (ParamId, ParamId)) -> V2 {
        V2 {
            x: self.scalar(p.0),
            y: self.scalar(p.1),
        }
    }
}
