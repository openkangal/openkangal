// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip on a board over a plane of metal.
//!
//! * At rest: E. Hammerstad, O. Jensen, "Accurate models for microstrip
//!   computer-aided design", IEEE MTT-S Digest 1980, 407, with their
//!   correction for the thickness of the strip.
//! * With the frequency: M. Kirschning, R. H. Jansen, Electron. Lett. 18
//!   (1982) 272, for the permittivity. The impedance is given as at rest.
//! * Losses: D. M. Pozar, Microwave Engineering, 4th ed., section 3.8; that
//!   in metal assumes an even current, so it is a rough value for strips
//!   narrower than the board is thick.

use super::{square, width_for, LineValues};
use crate::{wave_number, Z0};
use std::f64::consts::{E, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Microstrip {
    /// mm.
    pub width: f64,
    /// Of the board, mm.
    pub height: f64,
    /// Of the strip, mm; may be 0.
    pub thickness: f64,
    pub permittivity: f64,
    pub loss_tangent: f64,
    /// ohm mm.
    pub resistivity: f64,
}

/// Of a strip in empty space, ohm; `u`: width over height.
pub(super) fn alone(u: f64) -> f64 {
    let f = 6.0 + (TAU - 6.0) * (-(30.666 / u).powf(0.7528)).exp();
    Z0 / TAU * (f / u + (1.0 + (2.0 / u).powi(2)).sqrt()).ln()
}

/// The permittivity a wave sees at rest.
pub(super) fn at_rest(u: f64, permittivity: f64) -> f64 {
    let e = permittivity;
    let u4 = u.powi(4);
    let a = 1.0
        + ((u4 + (u / 52.0).powi(2)) / (u4 + 0.432)).ln() / 49.0
        + (1.0 + (u / 18.1).powi(3)).ln() / 18.7;
    let b = 0.564 * ((e - 0.9) / (e + 3.0)).powf(0.053);
    0.5 * (e + 1.0) + 0.5 * (e - 1.0) * (1.0 + 10.0 / u).powf(-a * b)
}

/// The permittivity at a frequency; `fh`: GHz times mm.
fn moving(u: f64, fh: f64, permittivity: f64, rest: f64) -> f64 {
    let e = permittivity;
    let p1 = 0.27488 + u * (0.6315 + 0.525 / (1.0 + 0.0157 * fh).powi(20))
        - 0.065683 * (-8.7513 * u).exp();
    let p2 = 0.33622 * (1.0 - (-0.03442 * e).exp());
    let p3 = 0.0363 * (-4.6 * u).exp() * (1.0 - (-(fh / 38.7).powf(4.97)).exp());
    let p4 = 1.0 + 2.751 * (1.0 - (-(e / 15.916).powi(8)).exp());
    let p = p1 * p2 * ((0.1844 + p3 * p4) * fh).powf(1.5763);
    e - (e - rest) / (1.0 + p)
}

impl Microstrip {
    fn is_usable(&self) -> bool {
        self.width > 0.0
            && self.height > 0.0
            && self.thickness >= 0.0
            && self.permittivity >= 1.0
            && self.loss_tangent >= 0.0
            && self.resistivity >= 0.0
    }

    /// Impedance and permittivity at rest.
    fn rest(&self) -> [f64; 2] {
        let u = self.width / self.height;
        let t = self.thickness / self.height;
        let (mut u1, mut ur) = (u, u);
        if t > 0.0 {
            let coth = 1.0 / (6.517 * u).sqrt().tanh();
            let wider = t / PI * (1.0 + 4.0 * E / (t * coth * coth)).ln();
            u1 += wider;
            ur += 0.5 * (1.0 + 1.0 / (self.permittivity - 1.0).sqrt().cosh()) * wider;
        }
        let e = at_rest(ur, self.permittivity);
        let ratio = alone(u1) / alone(ur);
        [alone(ur) / e.sqrt(), e * ratio * ratio]
    }

    /// That of an even filling while nothing moves; `None` when it is no line.
    pub(crate) fn resting_permittivity(&self) -> Option<f64> {
        self.is_usable().then(|| self.rest()[1])
    }

    /// `None` when it is no line.
    pub fn at(&self, frequency: f64) -> Option<LineValues> {
        if !(self.is_usable() && frequency > 0.0) {
            return None;
        }
        let [impedance, rest] = self.rest();
        let u = self.width / self.height;
        let e = moving(u, 1e-9 * frequency * self.height, self.permittivity, rest);
        let inside = match self.permittivity - 1.0 {
            // The part of the field in the board.
            d if d > 1e-9 => self.permittivity * (e - 1.0) / (d * e),
            _ => 0.0,
        };
        let k = wave_number(frequency);
        Some(LineValues {
            impedance,
            permittivity: e,
            in_metal: square(frequency, self.resistivity) / (impedance * self.width),
            in_insulator: 0.5 * k * e.sqrt() * inside * self.loss_tangent,
        })
    }

    /// With the width that has this impedance; `None` when there is none
    /// between 0.01 and 100 times the height.
    pub fn with_impedance(self, wanted: f64) -> Option<Microstrip> {
        let of = |width: f64| Microstrip { width, ..self };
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

    const BOARD: Microstrip = Microstrip {
        width: 3.0,
        height: 1.0,
        thickness: 0.0,
        permittivity: 2.2,
        loss_tangent: 0.001,
        resistivity: 1.72e-5,
    };

    /// Wide strips are plates with a field at the edges, narrow ones wires
    /// over a plane: `60 ln(8/u)`.
    #[test]
    fn its_ends_are_known() {
        let wire = alone(0.01);
        assert!((wire - Z0 / TAU * 800f64.ln()).abs() < 1e-2 * wire);
        let plate = alone(200.0) * 200.0 / Z0;
        assert!(plate > 0.95 && plate < 1.0, "{plate}");
        assert!((at_rest(1000.0, 4.0) - 4.0).abs() < 0.05);
        assert!((at_rest(1e-4, 4.0) - 2.5).abs() < 0.1);
    }

    /// Pozar, example 3.7: 50 ohm on 1.27 mm (0.05 in) of permittivity 2.2
    /// take 3.081 times the height and give 1.87. That 1.87 is of the rounder
    /// formula there, `1.6 + 0.6 / sqrt(1 + 12 / u)`, good to one percent; the
    /// one used here, worked out by hand for this width, gives 1.881:
    /// `1.6 + 0.6 (1 + 10 / u)^-0.524`.
    #[test]
    fn fifty_ohm_on_a_board_of_ptfe() {
        let line = Microstrip {
            height: 1.27,
            ..BOARD
        };
        let line = line.with_impedance(50.0).unwrap();
        assert!((line.width / 1.27 - 3.081).abs() < 0.03, "{}", line.width);
        let v = line.at(1e6).unwrap();
        let by_hand = 1.6 + 0.6 * (1.0 + 10.0 / 3.081f64).powf(-0.524);
        assert!(
            (v.permittivity - by_hand).abs() < 1e-3,
            "{}",
            v.permittivity
        );
        assert!((v.permittivity / 1.87 - 1.0).abs() < 0.01);
        assert!((v.impedance - 50.0).abs() < 1e-9);
        assert_eq!(BOARD.with_impedance(1e4), None);
    }

    /// Alumina of 1 mm under a strip as wide, at 20 GHz: 7.80307 by the formula used here, worked
    /// out by hand, and 7.75845 by that of M. Kobayashi, IEEE Trans. MTT 36 (1988) 1246, which
    /// was fitted to other computed fields. Both give themselves 0.6 %.
    #[test]
    fn a_fast_wave_on_alumina() {
        let line = Microstrip {
            width: 1.0,
            permittivity: 9.7,
            ..BOARD
        };
        let slow = line.resting_permittivity().unwrap();
        assert!((slow - 6.515_910).abs() < 1e-5, "{slow}");
        let fast = line.at(2e10).unwrap().permittivity;
        assert!((fast - 7.803_07).abs() < 1e-4, "{fast}");
        assert!((fast / 7.758_45 - 1.0).abs() < 0.01, "{fast}");
    }

    #[test]
    fn a_fast_wave_goes_into_the_board() {
        let slow = BOARD.at(1e8).unwrap().permittivity;
        let fast = BOARD.at(1e10).unwrap().permittivity;
        let end = BOARD.at(3e12).unwrap().permittivity;
        assert!(slow < fast && fast < end && end < 2.2);
        assert!((end - 2.2).abs() < 0.02);
        // A thick strip has a little less.
        let thick = Microstrip {
            thickness: 0.035,
            ..BOARD
        };
        let (a, b) = (thick.rest()[0], BOARD.rest()[0]);
        assert!(a < b && a > 0.96 * b);
        assert!(BOARD.at(1e9).unwrap().loss() > 0.0);
    }
}
