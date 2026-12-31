// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip on a board with ground at both sides, and with or without metal
//! below, at rest and without thickness: by turning half the plane into a
//! rectangle (G. Ghione, C. Naldi, Electron. Lett. 20 (1984) 179).

use super::{elliptic, in_insulator, width_for, LineValues};
use crate::Z0;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coplanar {
    /// mm.
    pub width: f64,
    /// Between the strip and the ground beside it, mm.
    pub slot: f64,
    /// Of the board, mm.
    pub height: f64,
    /// Is there metal below the board?
    pub metal_below: bool,
    pub permittivity: f64,
    pub loss_tangent: f64,
}

/// `K(k) / K(k')`.
fn over(k: f64) -> f64 {
    let other = ((1.0 - k) * (1.0 + k)).sqrt();
    elliptic(other) / elliptic(k)
}

impl Coplanar {
    fn is_usable(&self) -> bool {
        let sizes = [self.width, self.slot, self.height];
        sizes.iter().all(|v| *v > 0.0 && v.is_finite())
            && self.permittivity >= 1.0
            && self.loss_tangent >= 0.0
    }

    /// Impedance and permittivity.
    fn rest(&self) -> [f64; 2] {
        let (w, wide) = (self.width, self.width + 2.0 * self.slot);
        let above = over(w / wide);
        let turned = |v: f64| 0.25 * PI * v / self.height;
        let (a, b) = (turned(w), turned(wide));
        let e = self.permittivity;
        if self.metal_below {
            let below = over(a.tanh() / b.tanh());
            let part = below / (above + below);
            let e = 1.0 + part * (e - 1.0);
            [0.5 * Z0 / e.sqrt() / (above + below), e]
        } else {
            // sinh a / sinh b, also for a thin board.
            let k = (a - b).exp() * (1.0 - (-2.0 * a).exp()) / (1.0 - (-2.0 * b).exp());
            let e = 1.0 + 0.5 * (e - 1.0) * over(k) / above;
            [0.25 * Z0 / e.sqrt() / above, e]
        }
    }

    /// The loss in metal is not known: `in_metal` is 0. `None` when it is no
    /// line.
    pub fn at(&self, frequency: f64) -> Option<LineValues> {
        if !(self.is_usable() && frequency > 0.0) {
            return None;
        }
        let [impedance, e] = self.rest();
        let inside = match self.permittivity - 1.0 {
            // The part of the field in the board.
            d if d > 1e-9 => self.permittivity * (e - 1.0) / (d * e),
            _ => 0.0,
        };
        Some(LineValues {
            impedance,
            permittivity: e,
            in_metal: 0.0,
            in_insulator: inside * in_insulator(frequency, e, self.loss_tangent),
        })
    }

    /// Does the strip see the metal below more than the ground beside it? Then
    /// it is really a strip on a board.
    pub fn is_microstrip(&self) -> bool {
        self.metal_below && self.height < self.width + 2.0 * self.slot
    }

    /// With the width that has this impedance and the same slots; `None` when
    /// there is none between 0.01 and 100 times the board.
    pub fn with_impedance(self, wanted: f64) -> Option<Coplanar> {
        let of = |width: f64| Coplanar { width, ..self };
        if !of(self.height).is_usable() {
            return None;
        }
        let limits = [0.01, 100.0].map(|u| u * self.height);
        width_for(wanted, limits, |w| of(w).rest()[0]).map(of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: Coplanar = Coplanar {
        width: 0.5,
        slot: 0.25,
        height: 0.635,
        metal_below: false,
        permittivity: 9.8,
        loss_tangent: 0.001,
    };

    #[test]
    fn with_and_without_metal_below() {
        let v = LINE.at(1e9).unwrap();
        assert!((v.impedance - 53.9031).abs() < 1e-3, "{}", v.impedance);
        assert!((v.permittivity - 4.99612).abs() < 1e-4);
        let below = Coplanar {
            metal_below: true,
            ..LINE
        };
        let v = below.at(1e9).unwrap();
        assert!((v.impedance - 45.6738).abs() < 1e-3, "{}", v.impedance);
        assert!((v.permittivity - 5.78736).abs() < 1e-4);
        // On a thick board half the field is in it.
        let thick = Coplanar {
            height: 100.0,
            ..LINE
        };
        assert!((thick.at(1e9).unwrap().permittivity - 5.4).abs() < 1e-3);
        let found = LINE.with_impedance(60.0).unwrap();
        assert!((found.at(1e9).unwrap().impedance - 60.0).abs() < 1e-9);
    }
}
