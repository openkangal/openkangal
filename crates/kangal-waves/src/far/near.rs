// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field anywhere outside of the surface around an antenna: each piece of
//! its currents is a small dipole, an electric one for `n × H` and a magnetic
//! one for `E × n`, whose field is known near and far (C. A. Balanis, Antenna
//! Theory, chapters 3 and 4).

use super::{FarField, Source};
use crate::vector::{add_c, cross, dot, C3, J, NOTHING, ONE};
use crate::Z0;
use kangal_field::tet::TRIANGLE;
use kangal_field::vec3::{norm, sub, V3};
use std::f64::consts::PI;

/// The field of the electric dipole `m`, A mm, at the way `d` from it:
/// V/mm and A/mm.
fn of_dipole(k: f64, m: C3, d: V3) -> (C3, C3) {
    let r = norm(d);
    let n = d.map(|v| v / r);
    let turn = (J * (-k * r)).exp() / (4.0 * PI * r);
    let q = ONE / (J * (k * r));
    let along = dot(n, m);
    let near = q + q * q;
    let e = [0, 1, 2].map(|i| {
        let across = m[i] - along * n[i];
        let rest = m[i] - along * (3.0 * n[i]);
        (across + rest * near) * turn * (J * (-k * Z0))
    });
    // m × n = -n × m.
    let h = cross(n, m).map(|v| v * turn * (ONE + q) * (J * -k));
    (e, h)
}

impl Source {
    fn field(&self, k: f64, at: V3) -> (C3, C3) {
        let d = sub(at, self.at);
        let (mut e, mut h) = of_dipole(k, self.electric, d);
        // The magnetic one by the same law with both fields exchanged.
        let (first, second) = of_dipole(k, self.magnetic, d);
        add_c(&mut h, ONE / (Z0 * Z0), first);
        add_c(&mut e, -ONE, second);
        (e, h)
    }
}

impl FarField {
    /// So far from the middle of the room places have to be, mm: one element
    /// outside of the surface.
    pub fn reach(&self) -> f64 {
        let r = |s: &Source| norm(s.at);
        // The images stand further out; the surface is about the first ones.
        let own = self.sources.len() >> self.mirrors.len();
        let radius = (self.sources[..own].iter())
            .map(r)
            .fold(0.0, kangal_field::larger);
        let area = 4.0 * PI * radius * radius / 2f64.powi(self.mirrors.len() as i32);
        let each = area * TRIANGLE.len() as f64 / own.max(1) as f64;
        radius + (2.0 * each).sqrt()
    }

    /// Both fields, V/mm and A/mm, at a place `from` the middle of the room;
    /// `None` nearer than [`FarField::reach`] and behind a mirror.
    pub fn near(&self, from: V3) -> Option<(C3, C3)> {
        let behind = |m: &super::Mirror| (from[m.axis] - self.offset(m)) * m.side < -1e-9;
        if norm(from) < self.reach() || self.mirrors.iter().any(behind) {
            return None;
        }
        Some(self.sum(from))
    }

    fn sum(&self, from: V3) -> (C3, C3) {
        let (mut e, mut h) = ([NOTHING; 3], [NOTHING; 3]);
        for s in &self.sources {
            let (own_e, own_h) = s.field(self.wave_number, from);
            add_c(&mut e, ONE, own_e);
            add_c(&mut h, ONE, own_h);
        }
        (e, h)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dipole, far};
    use super::*;
    use crate::c64;
    use std::f64::consts::TAU;

    const WAVE: f64 = TAU / 100.0;

    #[track_caller]
    fn same(value: c64, re: f64, im: f64, part: f64) {
        let wanted = c64::new(re, im);
        let off = (value - wanted).norm();
        assert!(off <= part * wanted.norm(), "{value} is not {wanted}");
    }

    /// 1 A mm along Z at a wave of 100 mm; worked out beside the program.
    #[test]
    fn a_small_dipole_near_and_far() {
        let one = dipole([0.0; 3], 2);
        let (e, h) = one.field(WAVE, [15.0, 0.0, 0.0]);
        same(e[2], -0.0655376, 0.1170792, 1e-5);
        same(h[1], 4.775588e-4, -9.02028e-5, 1e-5);
        let (e, _) = one.field(WAVE, [0.0, 0.0, 15.0]);
        same(e[2], -0.0721123, -0.3817828, 1e-5);
        let (e, _) = one.field(WAVE, [1000.0, 0.0, 0.0]);
        assert!((e[2].norm() / 1.883413e-3 - 1.0).abs() < 1e-5);
    }

    /// The currents on a ball around a dipole that is not in its middle: the
    /// field outside comes back, inside there is none.
    #[test]
    fn a_ball_of_currents_stands_for_what_is_in_it() {
        let own = dipole([5.0, -3.0, 8.0], 2);
        // Points of Gauss along the axis, even ones around.
        let (rows, columns, radius) = (24, 48, 40.0);
        let mut sources = Vec::new();
        for (x, w) in gauss(rows) {
            let s = (1.0 - x * x).sqrt();
            for j in 0..columns {
                let phi = TAU * j as f64 / columns as f64;
                let n = [s * phi.cos(), s * phi.sin(), x];
                let at = n.map(|v| radius * v);
                let (e, h) = own.field(WAVE, at);
                let area = w * radius * radius * TAU / columns as f64;
                sources.push(Source {
                    at,
                    electric: cross(n, h).map(|v| v * area),
                    magnetic: cross(n, e).map(|v| v * -area),
                });
            }
        }
        let mut f = far(sources, Vec::new());
        f.wave_number = WAVE;
        let at = [60.0, 10.0, 20.0];
        let (e, _) = f.near(at).unwrap();
        same(e[2], 0.0205351, 0.0219754, 1e-5);
        let (_, h) = f.near(at).unwrap();
        let (_, wanted) = own.field(WAVE, at);
        assert!((h[1] - wanted[1]).norm() < 1e-6 * wanted[1].norm());
        assert!(f.near([5.0, 3.0, 2.0]).is_none());
        let (inside, _) = f.sum([5.0, 3.0, 2.0]);
        assert!(inside.iter().all(|v| v.norm() < 1e-8), "{inside:?}");
    }

    /// The zeros of a Legendre polynomial and their weights.
    fn gauss(n: usize) -> Vec<(f64, f64)> {
        let one = |i: usize| {
            let mut x = (PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
            let mut slope = 1.0;
            for _ in 0..50 {
                let (mut a, mut b) = (1.0, x);
                for k in 2..=n {
                    let k = k as f64;
                    (a, b) = (b, ((2.0 * k - 1.0) * x * b - (k - 1.0) * a) / k);
                }
                slope = n as f64 * (x * b - a) / (x * x - 1.0);
                x -= b / slope;
            }
            (x, 2.0 / ((1.0 - x * x) * slope * slope))
        };
        (0..n).map(one).collect()
    }
}
