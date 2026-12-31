// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip in the middle between two planes of metal.
//!
//! * Without thickness exactly, by elliptic integrals: S. B. Cohn, IRE
//!   Trans. Microw. Theory Tech. 2 (1954) 52.
//! * With thickness: H. A. Wheeler, IEEE Trans. Microw. Theory Tech. 26
//!   (1978) 866, said to be good to half a percent for `w > (b - t) / 10`.
//! * The loss in metal follows from what the impedance gains when all metal
//!   gives way by half its skin (H. A. Wheeler, Proc. IRE 30 (1942) 412).

use super::{elliptic, in_insulator, square, width_for, LineValues};
use crate::Z0;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stripline {
    /// mm.
    pub width: f64,
    /// Between the planes, mm.
    pub distance: f64,
    /// Of the strip, mm; may be 0.
    pub thickness: f64,
    pub permittivity: f64,
    pub loss_tangent: f64,
    /// ohm mm.
    pub resistivity: f64,
}

/// ohm, with nothing between; `t` 0.
fn thin(w: f64, b: f64) -> f64 {
    let x = 0.5 * PI * w / b;
    // K(k') / K(k) with k = tanh x.
    Z0 / 4.0 * elliptic(x.tanh()) / elliptic(1.0 / x.cosh())
}

fn thick(w: f64, b: f64, t: f64) -> f64 {
    let x = t / b;
    let m = 2.0 / (1.0 + 2.0 / 3.0 * x / (1.0 - x));
    let a = (x / (2.0 - x)).powi(2) + (0.0796 * x / (w / b + 1.1 * x)).powf(m);
    let wider = x / (PI * (1.0 - x)) * (1.0 - 0.5 * a.ln());
    let y = 8.0 / PI / (w / (b - t) + wider);
    Z0 / (4.0 * PI) * (1.0 + 0.5 * y * (y + (y * y + 6.27).sqrt())).ln()
}

/// ohm, with nothing between.
fn empty(w: f64, b: f64, t: f64) -> f64 {
    match t > 0.0 {
        true => thick(w, b, t),
        false => thin(w, b),
    }
}

impl Stripline {
    fn is_usable(&self) -> bool {
        self.width > 0.0
            && self.thickness >= 0.0
            && self.distance > self.thickness
            && self.permittivity >= 1.0
            && self.loss_tangent >= 0.0
            && self.resistivity >= 0.0
    }

    fn impedance(&self) -> f64 {
        empty(self.width, self.distance, self.thickness) / self.permittivity.sqrt()
    }

    /// Without a thickness the loss in metal has no end at the edges; that of
    /// a strip of a thousandth of the distance is given then.
    fn in_metal(&self, frequency: f64) -> f64 {
        let t = self.thickness.max(1e-3 * self.distance);
        let of = |d: f64| empty(self.width - d, self.distance + d, t - d);
        let d = 1e-3 * t;
        let slope = (of(d) - of(-d)) / (2.0 * d);
        let own = empty(self.width, self.distance, t);
        // α = Rs/(2 Z0) times the change over Z, of the empty line, by the
        // depth all metal gives way; `d` is twice that.
        let index = self.permittivity.sqrt();
        square(frequency, self.resistivity) * index / (Z0 * own) * slope
    }

    /// `None` when it is no line.
    pub fn at(&self, frequency: f64) -> Option<LineValues> {
        (self.is_usable() && frequency > 0.0).then(|| LineValues {
            impedance: self.impedance(),
            permittivity: self.permittivity,
            in_metal: self.in_metal(frequency),
            in_insulator: in_insulator(frequency, self.permittivity, self.loss_tangent),
        })
    }

    /// With the width that has this impedance; `None` when there is none
    /// between 0.01 and 100 times the distance.
    pub fn with_impedance(self, wanted: f64) -> Option<Stripline> {
        let of = |width: f64| Stripline { width, ..self };
        if !of(self.distance).is_usable() {
            return None;
        }
        let limits = [0.01, 100.0].map(|u| u * self.distance);
        width_for(wanted, limits, |w| of(w).impedance()).map(of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: Stripline = Stripline {
        width: 2.66,
        distance: 3.2,
        thickness: 0.0,
        permittivity: 2.2,
        loss_tangent: 0.001,
        resistivity: 1.724e-5,
    };

    /// Pozar, example 3.5: 50 ohm between planes 3.2 mm apart in 2.2 take
    /// 2.66 mm; with copper of 0.01 mm at 10 GHz it loses 0.122 Np/m in
    /// metal and 0.155 Np/m in the insulator.
    #[test]
    fn the_example_of_the_book() {
        let v = LINE.at(1e10).unwrap();
        assert!((v.impedance - 50.0).abs() < 0.6, "{}", v.impedance);
        assert!((v.in_insulator - 0.155e-3).abs() < 1e-6);
        let real = Stripline {
            thickness: 0.01,
            ..LINE
        };
        let metal = real.at(1e10).unwrap().in_metal;
        assert!((metal - 0.122e-3).abs() < 0.02e-3, "{metal}");
    }

    /// Both formulas say the same of a very thin strip.
    #[test]
    fn thick_and_thin_meet() {
        for w in [0.2, 0.5, 1.0, 3.0] {
            let (a, b) = (thin(w, 1.0), thick(w, 1.0, 1e-9));
            assert!((a / b - 1.0).abs() < 6e-3, "{w}: {a} {b}");
        }
        // Wide: two plates with 0.4413 of the distance added at the edges.
        let wide = Z0 / 4.0 / (20.0 + 0.4413);
        assert!((thin(20.0, 1.0) / wide - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_width_is_found_for_an_impedance() {
        let line = LINE.with_impedance(75.0).unwrap();
        assert!((line.at(1e9).unwrap().impedance - 75.0).abs() < 1e-9);
        assert!(line.width < LINE.width);
        assert_eq!(LINE.with_impedance(1000.0), None);
    }
}
