// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the shape of a prototype to a ladder between resistances: capacitors
//! across the line, and in it coils, or for each frequency at which nothing
//! goes through a coil and a capacitor side by side.

use super::poly;
use super::steep::Shape;
use crate::vector::{J, NOTHING};
use faer::c64;

/// Source and edge are 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// A capacitor across the line.
    Across(f64),
    /// A coil in it.
    Along(f64),
    /// A coil and a capacitor side by side in it.
    Trap { coil: f64, capacitor: f64 },
}

impl Part {
    fn is_real(&self) -> bool {
        let good = |v: f64| v > 1e-9 && v.is_finite();
        match *self {
            Part::Across(v) | Part::Along(v) => good(v),
            Part::Trap { coil, capacitor } => good(coil) && good(capacitor),
        }
    }
}

/// `p` over `s² + w²`, which goes without a rest.
fn without(p: &[c64], w: f64) -> Vec<c64> {
    let mut rest = p.to_vec();
    let mut out = vec![NOTHING; p.len().saturating_sub(2)];
    for i in (0..out.len()).rev() {
        out[i] = rest[i + 2];
        let v = rest[i + 2];
        rest[i] -= v * (w * w);
    }
    out
}

/// Starts with a capacitor across. The traps come in the order of `zeros`.
fn in_turn(shape: &Shape, zeros: &[f64]) -> Option<(Vec<Part>, f64)> {
    let n = shape.e.len() - 1;
    let one = c64::new(1.0, 0.0);
    let mut num = poly::plus(&shape.e, one, &shape.f);
    let mut den = poly::plus(&shape.e, -one, &shape.f);
    // Both begin with the same highest number.
    den.truncate(n);
    let mut out = Vec::with_capacity(n);
    for w in zeros {
        let s = J * *w;
        let c = (poly::value(&num, s) / poly::value(&den, s) / s).re;
        num = poly::plus(&num, -one * c, &poly::times(&den, &[NOTHING, one]));
        num = without(&num, *w);
        let b = (poly::value(&den, s) / (poly::value(&num, s) * s)).re;
        den = poly::plus(&den, -one * b, &poly::times(&num, &[NOTHING, one]));
        den = without(&den, *w);
        out.push(Part::Across(c));
        out.push(Part::Trap {
            coil: b / (w * w),
            capacitor: 1.0 / b,
        });
    }
    // The rest is a simple ladder: the highest numbers over each other.
    let load = loop {
        let g = (num.last()? / den.last()?).re;
        let across = out.len() % 2 == 0;
        out.push(match across {
            true => Part::Across(g),
            false => Part::Along(g),
        });
        num = poly::plus(&num, -one * g, &poly::times(&den, &[NOTHING, one]));
        if den.len() == 1 {
            // An admittance beside a capacitor, a resistance behind a coil.
            let last = (num[0] / den[0]).re;
            break if across { 1.0 / last } else { last };
        }
        // Two numbers go with each part.
        num.truncate(den.len() - 1);
        std::mem::swap(&mut num, &mut den);
    };
    let good = out.iter().all(Part::is_real) && load > 0.0 && load.is_finite();
    good.then_some((out, load))
}

/// The ladder, and what it ends in; `None` when no order of the traps gives
/// parts that exist.
pub(super) fn ladder(shape: &Shape) -> Option<(Vec<Part>, f64)> {
    // Of all orders, by turning over the last ones first.
    fn all(left: &[f64], done: &mut Vec<f64>, shape: &Shape) -> Option<(Vec<Part>, f64)> {
        if left.is_empty() {
            return in_turn(shape, done);
        }
        for i in 0..left.len() {
            let mut rest = left.to_vec();
            done.push(rest.remove(i));
            let found = all(&rest, done, shape);
            done.pop();
            if found.is_some() {
                return found;
            }
        }
        None
    }
    all(&shape.zeros, &mut Vec::new(), shape)
}
