// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filters of resonators that hand waves to each other, such as cavities or
//! blocks of ceramic: how strongly each pair has to be coupled, with or without
//! frequencies at which nothing goes through (R. J. Cameron, IEEE Trans.
//! Microw. Theory Tech. 47 (1999) 433 and 51 (2003) 1). The frequency `w` is
//! that of the prototype: `(f/f0 - f0/f)` over the band, from -1 to 1 inside.

use super::poly;
use crate::vector::{J, NOTHING, ONE};
use crate::Matrix;
use faer::c64;

pub const MOST: usize = 10;

/// The source is number 0, then the resonators, then the load.
#[derive(Clone, Debug, PartialEq)]
pub struct Couplings {
    pub size: usize,
    pub values: Vec<f64>,
}

fn real(v: f64) -> c64 {
    c64::new(v, 0.0)
}

/// In `s` where it was in `w = -j s`.
fn in_s(p: &[c64]) -> Vec<c64> {
    let mut by = ONE;
    let turned = p.iter().map(|c| {
        let out = c * by;
        by *= -J;
        out
    });
    turned.collect()
}

fn power(n: usize) -> c64 {
    [ONE, J, -ONE, -J][n % 4]
}

impl Couplings {
    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.values[i * self.size + j]
    }

    fn set(&mut self, i: usize, j: usize, v: f64) {
        self.values[i * self.size + j] = v;
    }

    /// `order` resonators, of which everywhere in the band no more than
    /// `echo` dB comes back, and nothing goes through at `zeros`, fewer than
    /// resonators and all outside the band. In the folded form: a row there and
    /// a row back, with couplings across. `None` when there is none.
    pub fn of(order: usize, echo: f64, zeros: &[f64]) -> Option<Couplings> {
        let good = (1..=MOST).contains(&order)
            && zeros.len() < order
            && zeros.iter().all(|w| w.abs() > 1.0 && w.is_finite())
            && echo > 0.1
            && echo < 100.0;
        if !good {
            return None;
        }
        // Where all comes back: ripples of one height between -1 and 1.
        let (mut u, mut v) = (vec![ONE], vec![NOTHING]);
        let wide = [real(-1.0), NOTHING, ONE];
        let turns = zeros.iter().map(|w| 1.0 / w);
        for q in turns.chain(vec![0.0; order - zeros.len()]) {
            let by = real((1.0 - q * q).sqrt());
            let step = [real(-q), ONE];
            let next = poly::plus(&poly::times(&u, &step), by, &poly::times(&v, &wide));
            v = poly::plus(&poly::times(&v, &step), by, &u);
            u = next;
        }
        u.truncate(order + 1);
        let lead = u[order];
        let f: Vec<c64> = u.iter().map(|c| c / lead).collect();
        let places: Vec<c64> = zeros.iter().map(|w| real(*w)).collect();
        let p = poly::of_roots(&places);
        let size = |p: &[c64]| poly::value(p, ONE).norm();
        let e = size(&p) / size(&f) / (10f64.powf(0.1 * echo) - 1.0).sqrt();
        let square = |p: &[c64]| poly::times(p, p);
        let sum = poly::plus(&square(&f), real(1.0 / (e * e)), &square(&p));
        let poles = poly::roots(&sum);
        let poles: Vec<c64> = poles.iter().filter(|r| r.im > 0.0).map(|r| J * r).collect();
        if poles.len() != order {
            return None;
        }
        Couplings::from_shape(&poles, &f, &p, e)?.folded()
    }

    /// All resonators side by side between source and load.
    fn from_shape(poles: &[c64], f: &[c64], p: &[c64], e: f64) -> Option<Couplings> {
        let n = poles.len();
        let zeros = p.len() - 1;
        let back = in_s(f);
        let turned = power(n);
        let through = power(zeros) * if (n - zeros) % 2 == 0 { J } else { ONE };
        let all = poly::plus(&poly::of_roots(poles), turned, &back);
        // The numbers are real and imaginary in turn, and the highest one, 2, is real.
        let half = |even: bool| -> Vec<c64> {
            let of = |(i, c): (usize, &c64)| match ((n - i) % 2 == 0) == even {
                true => real(c.re),
                false => J * c.im,
            };
            all.iter().enumerate().map(of).collect()
        };
        // The half with the highest power, which is real, stands below.
        let (below, above) = (half(true), half(false));
        let p: Vec<c64> = in_s(p).iter().map(|c| c * through / e).collect();
        let slope = poly::slope(&below);
        let top = below
            .iter()
            .map(|c| c.norm())
            .fold(0.0, kangal_field::larger);
        let count = below.iter().rposition(|c| c.norm() > 1e-10 * top)?;
        let own = poly::roots(&below[..=count]);
        if own.len() != n {
            return None;
        }
        let mut out = Couplings {
            size: n + 2,
            values: vec![0.0; (n + 2) * (n + 2)],
        };
        for (i, s) in own.iter().enumerate() {
            let under = poly::value(&slope, *s);
            let load = (poly::value(&above, *s) / under).re;
            let both = (poly::value(&p, *s) / under).re;
            if !(load > 0.0) {
                return None;
            }
            let k = i + 1;
            out.set(k, k, -s.im);
            for (j, v) in [(n + 1, load.sqrt()), (0, both / load.sqrt())] {
                out.set(k, j, v);
                out.set(j, k, v);
            }
        }
        Some(out)
    }

    /// Turns two resonators into each other, which changes nothing outside.
    fn turn(&mut self, i: usize, j: usize, angle: f64) {
        let (sin, cos) = angle.sin_cos();
        for k in 0..self.size {
            let (a, b) = (self.at(i, k), self.at(j, k));
            self.set(i, k, cos * a - sin * b);
            self.set(j, k, sin * a + cos * b);
        }
        for k in 0..self.size {
            let (a, b) = (self.at(k, i), self.at(k, j));
            self.set(k, i, cos * a - sin * b);
            self.set(k, j, sin * a + cos * b);
        }
    }

    fn folded(mut self) -> Option<Couplings> {
        let (mut lo, mut hi) = (0, self.size - 1);
        while hi - lo > 2 {
            for c in (lo + 2..hi).rev() {
                let angle = -self.at(lo, c).atan2(self.at(lo, c - 1));
                self.turn(c - 1, c, angle);
            }
            lo += 1;
            if hi - lo <= 2 {
                break;
            }
            for r in lo + 1..hi - 1 {
                let angle = self.at(r, hi).atan2(self.at(r + 1, hi));
                self.turn(r, r + 1, angle);
            }
            hi -= 1;
        }
        // The signs along the row are free: all of them as plus.
        for k in 1..self.size {
            if self.at(k - 1, k) < 0.0 {
                for j in 0..self.size {
                    let v = -self.at(k, j);
                    self.set(k, j, v);
                    let v = -self.at(j, k);
                    self.set(j, k, v);
                }
            }
        }
        let good = self.values.iter().all(|v| v.is_finite());
        self.values
            .iter_mut()
            .filter(|v| v.abs() < 1e-7)
            .for_each(|v| *v = 0.0);
        good.then_some(self)
    }

    /// What comes back and what goes through at a frequency of the prototype.
    pub fn answers(&self, w: f64) -> Option<[c64; 2]> {
        let last = self.size - 1;
        let a = Matrix::of(self.size, |i, j| {
            let own = match i == j {
                true if i == 0 || i == last => ONE,
                true => J * w,
                false => NOTHING,
            };
            own + J * self.at(i, j)
        });
        let back = a.inverse()?;
        Some([ONE - back.at(0, 0) * 2.0, back.at(last, 0) * 2.0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decibel;
    use crate::filters::{prototype, Response};

    #[test]
    fn four_resonators_with_two_zeros() {
        let m = Couplings::of(4, 20.0, &[-1.8, 1.8]).unwrap();
        for (i, j, known) in [
            (0, 1, 1.020761),
            (4, 5, 1.020761),
            (1, 2, 0.856029),
            (3, 4, 0.856029),
            (2, 3, 0.786034),
            (1, 4, -0.219665),
        ] {
            let found = m.at(i, j);
            assert!((found - known).abs() < 1e-5, "{i} {j}: {found}");
        }
        assert!(decibel(m.answers(1.8).unwrap()[1]) < -150.0);
        assert!((decibel(m.answers(3.0).unwrap()[1]) + 28.6993).abs() < 1e-3);
        let most = (0..=200).map(|i| m.answers(-1.0 + 0.01 * f64::from(i)).unwrap()[0]);
        assert!((most.map(decibel).fold(f64::MIN, f64::max) + 20.0).abs() < 1e-3);
    }

    /// Without zeros it is the ladder: `1 / sqrt(g_i g_i+1)`.
    #[test]
    fn without_zeros_it_is_the_ladder() {
        // 20 dB back are 0.0436 dB of ripple.
        let ripple = -10.0 * (1.0f64 - 0.01).log10();
        for n in 1..=5 {
            let m = Couplings::of(n, 20.0, &[]).unwrap();
            let mut g = vec![1.0];
            g.extend(prototype(Response::Ripple(ripple), n).unwrap());
            for i in 0..=n {
                let known = 1.0 / (g[i] * g[i + 1]).sqrt();
                assert!((m.at(i, i + 1) - known).abs() < 1e-6, "{n} {i}: {m:?}");
            }
        }
        assert_eq!(Couplings::of(4, 20.0, &[0.5]), None);
        assert_eq!(Couplings::of(2, 20.0, &[2.0, 3.0]), None);
    }
}
