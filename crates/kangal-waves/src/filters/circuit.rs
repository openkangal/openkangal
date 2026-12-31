// SPDX-License-Identifier: AGPL-3.0-or-later
//! A circuit of branches in a line and across it, and what it does at a
//! frequency: the check of a filter, also with coils and capacitors that
//! lose something.

use crate::scatter::Matrix;
use crate::vector::{J, NOTHING, ONE};
use faer::c64;
use std::f64::consts::TAU;

/// Coils in H, capacitors in F.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Element {
    Coil(f64),
    Capacitor(f64),
    /// A coil and a capacitor, one after the other.
    InSeries(f64, f64),
    /// A coil and a capacitor side by side.
    SideBySide(f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch {
    /// From the line to ground, not in the line.
    pub across: bool,
    pub element: Element,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    /// ohm.
    pub source: f64,
    pub branches: Vec<Branch>,
    /// ohm.
    pub load: f64,
}

/// How good the parts are: what swings over what is lost. `None`: nothing is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quality {
    pub coils: Option<f64>,
    pub capacitors: Option<f64>,
}

impl Element {
    fn impedance(&self, w: f64, q: &Quality) -> c64 {
        let lost = |q: Option<f64>| q.map_or(0.0, |q| 1.0 / q);
        let coil = |l: f64| (J + ONE * lost(q.coils)) * (w * l);
        let capacitor = |c: f64| ONE / ((J + ONE * lost(q.capacitors)) * (w * c));
        match *self {
            Element::Coil(l) => coil(l),
            Element::Capacitor(c) => capacitor(c),
            Element::InSeries(l, c) => coil(l) + capacitor(c),
            Element::SideBySide(l, c) => {
                let sum = ONE / coil(l) + ONE / capacitor(c);
                ONE / sum
            }
        }
    }
}

/// ohm: a coil and a capacitor in tune are no short and no gap in numbers.
const LEAST: f64 = 1e-12;

fn held(z: c64) -> c64 {
    let size = z.norm();
    if size < LEAST {
        ONE * LEAST
    } else if size < 1.0 / LEAST {
        z
    } else {
        // Also what is no number: one over nothing.
        ONE / LEAST
    }
}

impl Circuit {
    /// The scattering parameters at a frequency in Hz, of a wave from the
    /// source first; each side refers to its own resistance.
    pub fn at(&self, frequency: f64, quality: &Quality) -> Matrix {
        let w = TAU * frequency;
        // Voltage and current at the source from those at the load.
        let mut chain = [ONE, NOTHING, NOTHING, ONE];
        for b in &self.branches {
            let z = held(b.element.impedance(w, quality));
            let [a, v, i, d] = chain;
            chain = match b.across {
                false => [a, a * z + v, i, i * z + d],
                true => [a + v / z, v, i + d / z, d],
            };
        }
        let [a, b, c, d] = chain;
        let (s, l) = (self.source, self.load);
        let all = a * l + b + c * (s * l) + d * s;
        let through = ONE * (2.0 * (s * l).sqrt()) / all;
        let mut out = Matrix::zero(2);
        out.set(0, 0, (a * l + b - c * (s * l) - d * s) / all);
        out.set(1, 1, (-a * l + b - c * (s * l) + d * s) / all);
        out.set(0, 1, through);
        out.set(1, 0, through);
        out
    }
}
