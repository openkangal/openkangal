// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filters of coils and capacitors: from what they shall let through to the
//! values of their elements, and a check of the circuit made of these.
//! After G. L. Matthaei, L. Young, E. M. T. Jones, Microwave Filters,
//! Impedance-Matching Networks, and Coupling Structures, chapter 4, and D. M.
//! Pozar, Microwave Engineering, 4th ed., sections 8.3 and 8.4.
//!
//! Units: Hz, ohm, H, F, dB.

mod circuit;
mod ladder;
mod poly;
mod prototype;
mod steep;

pub mod coupling;
pub mod on_lines;
pub mod spread;

pub use circuit::{Branch, Circuit, Element, Quality};
pub use prototype::{order_for, prototype, Response};

use ladder::Part;
use std::f64::consts::TAU;

/// What goes through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pass {
    /// What lies below.
    Below(f64),
    /// What lies above.
    Above(f64),
    /// What lies between, or what does not.
    Between(f64, f64),
    Outside(f64, f64),
}

/// A filter as it is wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub response: Response,
    pub order: usize,
    pub pass: Pass,
    /// Of the source, ohm.
    pub resistance: f64,
    /// Does the first element lie across the line, not in it?
    pub starts_across: bool,
}

/// The most elements of a prototype.
pub const MOST_ORDER: usize = 20;

impl Pass {
    fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        match *self {
            Pass::Below(f) | Pass::Above(f) => good(f),
            Pass::Between(a, b) | Pass::Outside(a, b) => good(a) && good(b) && b > a,
        }
    }

    /// The frequency of the prototype, whose edge is 1, that a frequency
    /// stands for.
    pub fn of_prototype(&self, f: f64) -> f64 {
        match *self {
            Pass::Below(edge) => f / edge,
            Pass::Above(edge) => -edge / f,
            Pass::Between(a, b) => {
                let middle = (a * b).sqrt();
                (f / middle - middle / f) * middle / (b - a)
            }
            Pass::Outside(a, b) => {
                let middle = (a * b).sqrt();
                (b - a) / middle / (middle / f - f / middle)
            }
        }
    }

    /// The branch an element of the prototype becomes: a coil of `g` in the
    /// line, or a capacitor of `g` across it. `r`: the resistance.
    fn branch(&self, g: f64, across: bool, r: f64) -> Branch {
        // A coil in the line and a capacitor across it follow the same rules
        // with their resistances turned over.
        let (coil, capacitor) = match across {
            false => (r, 1.0 / r),
            true => (1.0 / r, r),
        };
        let pair = |first: f64, second: f64| match across {
            // The coil comes first in both.
            false => (first, second),
            true => (second, first),
        };
        let element = match *self {
            Pass::Below(edge) => {
                let v = g / (TAU * edge);
                match across {
                    false => Element::Coil(v * coil),
                    true => Element::Capacitor(v * coil),
                }
            }
            Pass::Above(edge) => {
                let v = 1.0 / (g * TAU * edge);
                match across {
                    false => Element::Capacitor(v * capacitor),
                    true => Element::Coil(v * capacitor),
                }
            }
            Pass::Between(a, b) => {
                let (middle, width) = (TAU * (a * b).sqrt(), (b - a) / (a * b).sqrt());
                let first = g / (width * middle) * coil;
                let second = width / (middle * g) * capacitor;
                let (l, c) = pair(first, second);
                match across {
                    false => Element::InSeries(l, c),
                    true => Element::SideBySide(l, c),
                }
            }
            Pass::Outside(a, b) => {
                let (middle, width) = (TAU * (a * b).sqrt(), (b - a) / (a * b).sqrt());
                let first = width * g / middle * coil;
                let second = 1.0 / (middle * width * g) * capacitor;
                let (l, c) = pair(first, second);
                match across {
                    false => Element::SideBySide(l, c),
                    true => Element::InSeries(l, c),
                }
            }
        };
        Branch { across, element }
    }

    /// What a coil and a capacitor side by side in the line become: one or two
    /// such pairs. With a band each frequency at which nothing goes through is
    /// there twice, once at each side of the middle.
    fn trap(&self, coil: f64, capacitor: f64, r: f64) -> Vec<Branch> {
        let pair = |l: f64, c: f64| Branch {
            across: false,
            element: Element::SideBySide(l * r, c / r),
        };
        // `b s / (s² + w²)` is a pair with `c = 1 / b` and `l = b / w²`.
        let of = |b: f64, w: f64| pair(b / (w * w), 1.0 / b);
        let two = |b: f64, wide: f64, middle: f64| {
            let half = 0.5 * wide;
            let a = (half + (1.0 + half * half).sqrt()).powi(2);
            let upper = b * a / (1.0 + a);
            vec![
                of(b / (1.0 + a), middle / a.sqrt()),
                of(upper, middle * a.sqrt()),
            ]
        };
        let zero = 1.0 / (coil * capacitor).sqrt();
        match *self {
            Pass::Below(edge) => {
                let w = TAU * edge;
                vec![pair(coil / w, capacitor / w)]
            }
            Pass::Above(edge) => {
                let w = TAU * edge;
                vec![pair(1.0 / (capacitor * w), 1.0 / (coil * w))]
            }
            Pass::Between(a, b) => {
                let (middle, width) = (TAU * (a * b).sqrt(), (b - a) / (a * b).sqrt());
                two(middle * width / capacitor, width * zero, middle)
            }
            Pass::Outside(a, b) => {
                let (middle, width) = (TAU * (a * b).sqrt(), (b - a) / (a * b).sqrt());
                two(middle * width * coil, width / zero, middle)
            }
        }
    }
}

/// The branch that does in the line what `b` does across it, and the other way:
/// both turned over at `r` ohm.
fn turned_over(b: &Branch, r: f64) -> Branch {
    let r2 = r * r;
    Branch {
        across: !b.across,
        element: match b.element {
            Element::Coil(l) => Element::Capacitor(l / r2),
            Element::Capacitor(c) => Element::Coil(c * r2),
            Element::InSeries(l, c) => Element::SideBySide(c * r2, l / r2),
            Element::SideBySide(l, c) => Element::InSeries(c * r2, l / r2),
        },
    }
}

impl Filter {
    /// Its circuit; `None` when it cannot be.
    pub fn circuit(&self) -> Option<Circuit> {
        let r = self.resistance;
        let good = self.pass.is_usable() && r > 0.0 && r.is_finite();
        if !good || !self.response.takes(self.order) {
            return None;
        }
        let (parts, load) = prototype::parts(self.response, self.order)?;
        let mut branches = Vec::with_capacity(2 * parts.len());
        for p in parts {
            match p {
                Part::Across(g) => branches.push(self.pass.branch(g, true, r)),
                Part::Along(g) => branches.push(self.pass.branch(g, false, r)),
                Part::Trap { coil, capacitor } => {
                    branches.extend(self.pass.trap(coil, capacitor, r));
                }
            }
        }
        let mut load = r * load;
        if !self.starts_across {
            branches.iter_mut().for_each(|b| *b = turned_over(b, r));
            load = r * r / load;
        }
        Some(Circuit {
            source: r,
            branches,
            load,
        })
    }

    /// What is held back at a frequency, dB, by the formula of the response.
    pub fn held_back(&self, f: f64) -> f64 {
        let ratio = self.response.ratio(self.order, self.pass.of_prototype(f));
        10.0 * (1.0 + ratio).log10()
    }
}

#[cfg(test)]
#[path = "../filter_tests.rs"]
mod tests;
