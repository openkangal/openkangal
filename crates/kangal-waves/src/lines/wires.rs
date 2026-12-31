// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two round wires beside each other, and one over a plane of metal. Exact for
//! smooth wires in an even filling (D. M. Pozar, Microwave Engineering, 4th
//! ed., table 2.1, with the arccosh kept); the loss in metal follows from
//! Wheeler's rule: all metal gives way by half its skin.

use super::{in_insulator, square, LineValues};
use crate::Z0;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wires {
    /// Of a wire, mm.
    pub diameter: f64,
    /// Between the middles of two wires, or of one from the plane, mm.
    pub distance: f64,
    pub over_plane: bool,
    pub permittivity: f64,
    pub loss_tangent: f64,
    /// ohm mm.
    pub resistivity: f64,
}

impl Wires {
    /// ohm, with nothing between.
    fn empty(&self, diameter: f64, distance: f64) -> f64 {
        match self.over_plane {
            true => Z0 / TAU * (2.0 * distance / diameter).acosh(),
            false => Z0 / PI * (distance / diameter).acosh(),
        }
    }

    fn is_usable(&self) -> bool {
        let least = if self.over_plane { 0.5 } else { 1.0 };
        self.diameter > 0.0
            && self.distance > least * self.diameter
            && self.distance.is_finite()
            && self.permittivity >= 1.0
            && self.loss_tangent >= 0.0
            && self.resistivity >= 0.0
    }

    /// `None` when it is no line.
    pub fn at(&self, frequency: f64) -> Option<LineValues> {
        if !(self.is_usable() && frequency > 0.0) {
            return None;
        }
        let (d, a) = (self.diameter, self.distance);
        let empty = self.empty(d, a);
        // Every wall steps back by `x`: the wire shrinks, the plane sinks.
        let sinks = if self.over_plane { 1.0 } else { 0.0 };
        let x = 1e-4 * d.min(a);
        let back = |x: f64| self.empty(d - 2.0 * x, a + sinks * x);
        let slope = (back(x) - back(-x)) / (2.0 * x);
        let index = self.permittivity.sqrt();
        let metal = square(frequency, self.resistivity) * index / (2.0 * Z0 * empty) * slope;
        Some(LineValues {
            impedance: empty / index,
            permittivity: self.permittivity,
            in_metal: metal,
            in_insulator: in_insulator(frequency, self.permittivity, self.loss_tangent),
        })
    }

    /// With the distance that has this impedance.
    pub fn with_impedance(self, wanted: f64) -> Option<Wires> {
        let turns = wanted * self.permittivity.sqrt() / Z0;
        let distance = match self.over_plane {
            true => 0.5 * self.diameter * (TAU * turns).cosh(),
            false => self.diameter * (PI * turns).cosh(),
        };
        let out = Wires { distance, ..self };
        (wanted > 0.0 && out.is_usable()).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIR: Wires = Wires {
        diameter: 1.0,
        distance: 5.0,
        over_plane: false,
        permittivity: 1.0,
        loss_tangent: 0.0,
        resistivity: 1.72e-5,
    };

    #[test]
    fn wires_have_their_impedance() {
        let v = PAIR.at(1e9).unwrap();
        assert!((v.impedance - 274.901).abs() < 1e-3, "{}", v.impedance);
        let one = Wires {
            distance: 3.0,
            over_plane: true,
            ..PAIR
        };
        let single = one.at(1e9).unwrap();
        assert!((single.impedance - 148.570).abs() < 1e-3);
        let found = PAIR.with_impedance(274.901).unwrap();
        assert!((found.distance - 5.0).abs() < 1e-4);
        // Far from each other the current is even: R' = 2 Rs / (pi d).
        let far = Wires {
            distance: 200.0,
            ..PAIR
        };
        let v = far.at(1e9).unwrap();
        let known = 2.0 * square(1e9, PAIR.resistivity) / PI / (2.0 * v.impedance);
        assert!((v.in_metal / known - 1.0).abs() < 1e-3);
        assert_eq!(
            Wires {
                distance: 0.9,
                ..PAIR
            }
            .at(1e9),
            None
        );
    }
}
