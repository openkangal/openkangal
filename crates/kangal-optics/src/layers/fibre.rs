// SPDX-License-Identifier: AGPL-3.0-or-later
//! The waves a round fibre carries: a core of one index in a cladding of a
//! smaller one that has no end (T. Nieddu, V. Gokhroo, S. Nic Chormaic,
//! Optical nanofibres and neutral atoms, 2015, equations 6 to 11).

use super::roots::zeros;
use crate::error::OpticsError;
use std::f64::consts::{PI, TAU};

const STEPS: usize = 1500;
/// Beyond this a fibre carries hundreds of waves: rays tell more.
const MOST: f64 = 60.0;
/// The first zero of J0: below it one wave alone is carried.
pub const ALONE: f64 = 2.404_825_557_695_773;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fibre {
    pub core: f64,
    pub cladding: f64,
    /// Of the core, µm.
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The field runs round about the axis.
    Te,
    /// The magnetic field does.
    Tm,
    /// Mixed ones.
    He,
    Eh,
    /// Where the step of the index is weak: several exact ones that are
    /// nearly alike.
    Weak,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub kind: Kind,
    /// Times the field turns round about the axis.
    pub order: u32,
    /// Its number among those of its kind and order, from 1 on.
    pub number: u32,
    /// How fast it swings across the core.
    pub u: f64,
    /// The index it feels.
    pub index: f64,
}

impl Wave {
    pub fn name(&self) -> String {
        let kind = match self.kind {
            Kind::Te => "TE",
            Kind::Tm => "TM",
            Kind::He => "HE",
            Kind::Eh => "EH",
            Kind::Weak => "LP",
        };
        format!("{kind}{},{}", self.order, self.number)
    }
}

/// J of the order `m`, by its integral over half a turn. The rule of equal
/// steps gives it exactly but for J of orders beyond the number of steps.
fn j(m: i32, x: f64) -> f64 {
    let n = 40 + 2 * x.abs().ceil() as usize + m.unsigned_abs() as usize;
    let of = |k: usize| {
        let a = PI * k as f64 / n as f64;
        (f64::from(m) * a - x * a.sin()).cos()
    };
    let inner: f64 = (1..n).map(of).sum();
    (inner + 0.5 * (of(0) + of(n))) / n as f64
}

/// K of the order `m`, by its integral over all hyperbolic angles.
fn k(m: i32, x: f64) -> f64 {
    const STEP: f64 = 0.05;
    let m = f64::from(m.abs());
    let of = |s: f64| {
        // Both parts as one power: neither grows without limit.
        let falls = -x * s.cosh();
        0.5 * ((falls + m * s).exp() + (falls - m * s).exp())
    };
    let end = (1.0 + 40.0 / x).acosh() + 0.2 * m;
    let count = (end / STEP).ceil() as usize;
    let inner: f64 = (1..=count).map(|i| of(STEP * i as f64)).sum();
    STEP * (inner + 0.5 * of(0.0))
}

/// The places where `f` of u and w is zero.
fn at(v: f64, f: impl Fn(f64, f64) -> f64) -> Vec<f64> {
    let of = |u: f64| f(u, (v * v - u * u).max(0.0).sqrt());
    // From 0 on rounding would show zeros that are none.
    zeros(&of, [0.02 * v, v * (1.0 - 1e-7)], STEPS)
}

impl Fibre {
    fn sound(&self, nm: f64) -> Result<(), OpticsError> {
        let sizes = [self.radius, nm, self.cladding];
        if !sizes.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(OpticsError::Value("a size of the fibre"));
        }
        if !(self.core > self.cladding) {
            return Err(OpticsError::Value(
                "the index of the core, no larger than that of the cladding,",
            ));
        }
        Ok(())
    }

    /// `V`: what decides how many waves there are.
    pub fn v(&self, nm: f64) -> f64 {
        let step = self.core * self.core - self.cladding * self.cladding;
        TAU * self.radius / (1e-3 * nm) * step.max(0.0).sqrt()
    }

    /// The light longer than this, nm, has one wave alone.
    pub fn alone_above(&self) -> f64 {
        self.v(1000.0) / ALONE * 1000.0
    }

    fn felt(&self, u: f64, nm: f64) -> f64 {
        let part = u * 1e-3 * nm / (TAU * self.radius);
        (self.core * self.core - part * part).sqrt()
    }

    /// `V`, when the waves of it can be looked for.
    fn small(&self, nm: f64) -> Result<f64, OpticsError> {
        self.sound(nm)?;
        let v = self.v(nm);
        if v > MOST {
            return Err(OpticsError::Value(
                "the core, too wide to look at each of its waves,",
            ));
        }
        Ok(v)
    }

    /// The waves of a weak step, which stand for two or four exact ones.
    pub fn weak(&self, nm: f64) -> Result<Vec<Wave>, OpticsError> {
        let v = self.small(nm)?;
        let mut out = Vec::new();
        for l in 0i32.. {
            let found = at(v, |u, w| {
                u * j(l + 1, u) * k(l, w) - w * k(l + 1, w) * j(l, u)
            });
            if found.is_empty() {
                break;
            }
            for (i, u) in (1..).zip(found) {
                out.push(Wave {
                    kind: Kind::Weak,
                    order: l.unsigned_abs(),
                    number: i,
                    u,
                    index: self.felt(u, nm),
                });
            }
        }
        out.sort_by(|a, b| a.u.total_cmp(&b.u));
        Ok(out)
    }

    /// The exact waves, the slowest first.
    pub fn exact(&self, nm: f64) -> Result<Vec<Wave>, OpticsError> {
        let v = self.small(nm)?;
        let ratio = (self.cladding / self.core).powi(2);
        let mut out = Vec::new();
        let mut keep = |kind: Kind, order: u32, number: u32, u: f64| {
            out.push(Wave {
                kind,
                order,
                number,
                u,
                index: self.felt(u, nm),
            });
        };
        for (kind, q) in [(Kind::Te, 1.0), (Kind::Tm, ratio)] {
            let found = at(v, |u, w| j(-1, u) * w * k(0, w) - q * k(1, w) * u * j(0, u));
            for (i, u) in (1..).zip(found) {
                keep(kind, 0, i, u);
            }
        }
        for l in 1i32.. {
            let found = at(v, |u, w| {
                let (ju, kw) = (j(l, u), k(l, w));
                let dj = 0.5 * (j(l - 1, u) - j(l + 1, u));
                let dk = -0.5 * (k(l - 1, w) + k(l + 1, w));
                let (x, y) = (dj * w * kw, dk * u * ju);
                let z = f64::from(l) * ju * kw;
                let n2 = self.felt(u, nm).powi(2) / (self.core * self.core);
                (x + y) * (x + ratio * y) - z * z * n2 * (v * v / (u * w)).powi(2)
            });
            if found.is_empty() {
                break;
            }
            // They take turns as u rises.
            for (i, u) in (0u32..).zip(found) {
                let kind = if i % 2 == 0 { Kind::He } else { Kind::Eh };
                keep(kind, l.unsigned_abs(), i / 2 + 1, u);
            }
        }
        out.sort_by(|a, b| a.u.total_cmp(&b.u));
        Ok(out)
    }

    /// The first wave as it lies across the fibre.
    pub fn first(&self, nm: f64) -> Result<First, OpticsError> {
        let v = self.small(nm)?;
        let u = self.weak(nm)?.first().map(|w| w.u);
        let u = u.ok_or(OpticsError::Value(
            "the core, too thin for its wave to be found,",
        ))?;
        Ok(First::new(u, (v * v - u * u).sqrt(), self.radius))
    }
}

/// The first wave of a fibre: J0 in the core, K0 about it.
#[derive(Clone, Copy, Debug)]
pub struct First {
    u: f64,
    w: f64,
    /// J0(u) and K0(w): the field is 1 at the edge of the core.
    edge: [f64; 2],
    radius: f64,
    /// Part of the light that runs in the core.
    pub in_core: f64,
    /// How wide the light is, µm (K. Petermann's second rule).
    pub width: f64,
}

/// Simpson's rule.
fn sum(f: impl Fn(f64) -> f64, [a, b]: [f64; 2]) -> f64 {
    const PARTS: usize = 600;
    let h = (b - a) / PARTS as f64;
    let weight = |i: usize| match i {
        0 | PARTS => 1.0,
        i if i % 2 == 1 => 4.0,
        _ => 2.0,
    };
    let all = (0..=PARTS).map(|i| weight(i) * f(a + h * i as f64));
    all.sum::<f64>() * h / 3.0
}

impl First {
    fn new(u: f64, w: f64, radius: f64) -> First {
        let mut out = First {
            u,
            w,
            edge: [j(0, u), k(0, w)],
            radius,
            in_core: 0.0,
            width: 0.0,
        };
        let far = out.far();
        let square = |r: f64| out.field(r).powi(2) * r;
        // The slope of the field has a formula of its own on each side.
        let within = |r: f64| (u * j(1, u * r) / out.edge[0]).powi(2) * r;
        let beside = |r: f64| (w * k(1, w * r) / out.edge[1]).powi(2) * r;
        let [core, about] = [[0.0, 1.0], [1.0, far]].map(|on| sum(square, on));
        let slopes = sum(within, [0.0, 1.0]) + sum(beside, [1.0, far]);
        let width = 2.0 * radius * (2.0 * (core + about) / slopes).sqrt();
        out.in_core = core / (core + about);
        out.width = width;
        out
    }

    /// In radii of the core: beyond it nothing counts.
    fn far(&self) -> f64 {
        1.0 + 30.0 / self.w
    }

    /// The field `r` radii of the core from the axis.
    fn field(&self, r: f64) -> f64 {
        if r <= 1.0 {
            j(0, self.u * r) / self.edge[0]
        } else {
            k(0, self.w * r) / self.edge[1]
        }
    }

    /// The part of a beam of laser light that goes in, its waist of the
    /// radius `waist` (µm, to 1/e² of the light) on the end of the fibre and
    /// in line with it. What the end throws back is not counted.
    pub fn takes_beam(&self, waist: f64) -> f64 {
        let own = waist / self.radius;
        let beam = |r: f64| (-(r / own).powi(2)).exp();
        self.shared(beam, self.far().max(6.0 * own))
    }

    /// The part of its light another fibre takes that stands in line with it
    /// and touches it.
    pub fn takes(&self, other: &First) -> f64 {
        let part = self.radius / other.radius;
        self.shared(
            |r| other.field(r * part),
            self.far().max(other.far() / part),
        )
    }

    fn shared(&self, other: impl Fn(f64) -> f64, far: f64) -> f64 {
        let over = |f: &dyn Fn(f64) -> f64| {
            // Pieces that grow outwards, so that a thin core is seen too.
            let mut all = sum(f, [0.0, 1.0]);
            let mut from = 1.0;
            while from < far {
                let to = (2.0 * from).min(far);
                all += sum(f, [from, to]);
                from = to;
            }
            all
        };
        let both = over(&|r| self.field(r) * other(r) * r);
        let own = over(&|r| self.field(r).powi(2) * r);
        let theirs = over(&|r| other(r).powi(2) * r);
        both * both / (own * theirs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TELECOM: Fibre = Fibre {
        core: 1.4504,
        cladding: 1.4447,
        radius: 4.1,
    };
    const THICK: Fibre = Fibre {
        core: 1.5,
        cladding: 1.45,
        radius: 3.0,
    };

    #[test]
    fn the_functions_have_their_tabled_values() {
        assert!(j(0, ALONE).abs() < 1e-14);
        assert!((j(1, 1.0) - 0.440_050_585_744_933_5).abs() < 1e-14);
        assert!((j(-1, 1.0) + 0.440_050_585_744_933_5).abs() < 1e-14);
        assert!((k(0, 1.0) - 0.421_024_438_240_708_3).abs() < 1e-14);
        assert!((k(1, 1.0) - 0.601_907_230_197_234_6).abs() < 1e-14);
    }

    #[test]
    fn a_fibre_of_a_long_line_carries_one_wave() {
        assert!((TELECOM.v(1550.0) - 2.135_017).abs() < 1e-6);
        let weak = TELECOM.weak(1550.0).unwrap();
        assert_eq!(weak.len(), 1);
        assert!((weak[0].index - 1.447_313_95).abs() < 1e-8);
        let exact = TELECOM.exact(1550.0).unwrap();
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].name(), "HE1,1");
        assert!((exact[0].index - 1.447_308_04).abs() < 1e-8);
        let first = TELECOM.first(1550.0).unwrap();
        assert!((first.in_core - 0.774_974).abs() < 1e-5, "{first:?}");
        assert!((first.width - 9.649_03).abs() < 1e-4, "{first:?}");
        let limit = TELECOM.alone_above();
        assert!((TELECOM.v(limit) - ALONE).abs() < 1e-12);
    }

    #[test]
    fn a_thick_core_carries_the_exact_waves() {
        assert!((THICK.v(1000.0) - 7.239_309).abs() < 1e-6);
        let all = THICK.exact(1000.0).unwrap();
        let of = |kind: &[Kind], order: u32| -> Vec<f64> {
            let own = |w: &&Wave| kind.contains(&w.kind) && w.order == order;
            all.iter().filter(own).map(|w| w.u).collect()
        };
        let near = |found: Vec<f64>, want: &[f64]| {
            assert_eq!(found.len(), want.len(), "{found:?} {want:?}");
            for (a, b) in found.iter().zip(want) {
                assert!((a - b).abs() < 2e-6, "{found:?} {want:?}");
            }
        };
        near(of(&[Kind::Te], 0), &[3.351_431, 6.033_950]);
        near(of(&[Kind::Tm], 0), &[3.373_576, 6.056_536]);
        let mixed = [Kind::He, Kind::Eh];
        near(
            of(&mixed, 1),
            &[2.117_694, 4.487_599, 4.811_326, 7.105_265, 7.193_480],
        );
        near(of(&mixed, 2), &[3.366_187, 5.547_503, 6.051_814]);
        near(of(&mixed, 3), &[4.497_875, 6.556_410, 7.117_643]);
        let weak = THICK.weak(1000.0).unwrap();
        let of = |order: u32| -> Vec<f64> {
            let own = weak.iter().filter(|w| w.order == order);
            own.map(|w| w.u).collect()
        };
        near(of(0), &[2.109_016, 4.795_394, 7.190_856]);
        near(of(1), &[3.351_431, 6.033_950]);
        near(of(2), &[4.477_084, 7.103_391]);
    }

    #[test]
    fn a_fibre_takes_all_the_light_of_its_like() {
        let first = TELECOM.first(1550.0).unwrap();
        assert!((first.takes(&first) - 1.0).abs() < 1e-12);
        // Its wave is nearly that of a laser beam, but not the same.
        let best = (20..80).map(|i| first.takes_beam(0.1 * f64::from(i)));
        let best = best.fold(f64::NEG_INFINITY, f64::max);
        assert!(best > 0.99 && best < 1.0, "{best}");
        let other = THICK.first(1550.0).unwrap();
        let (there, back) = (first.takes(&other), other.takes(&first));
        assert!(
            (there - back).abs() < 1e-6 && there < 0.95,
            "{there} {back}"
        );
    }

    #[test]
    fn what_guides_nothing_is_refused() {
        let wrong = Fibre { core: 1.4, ..THICK };
        assert!(wrong.exact(1000.0).is_err());
        let wide = Fibre {
            radius: 100.0,
            ..THICK
        };
        assert!(wide.weak(1000.0).is_err());
    }
}
