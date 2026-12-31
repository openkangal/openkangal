// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the wire of a wound coil loses beyond a steady current
//! (docs/design/electro.md, "The wire of a coil").
//!
//! The field is computed with the current spread evenly over the coil. Each
//! round strand then loses more for two reasons, which do not disturb each
//! other because the one is even and the other odd across it (J. A. Ferreira,
//! IEEE Trans. Power Electron. 9 (1994) 127):
//!
//! * its own field pushes the current to its skin:
//!   `R / R0 = Re(k a J0(k a) / 2 J1(k a))`, `k = (1 - j) / δ`;
//! * the field of all others drives currents in it, by length
//!   `ω μ0 π a² L (2 H² across + H² along)`, `L = -Im(J2(k a) / J0(k a))`.
//!
//! The strands of a turn are taken as twisted so that each has the same part
//! of the current (C. R. Sullivan, IEEE Trans. Power Electron. 14 (1999) 283).
//! What their currents do to the field around them is left out.

use super::judge::skin_depth;
use super::model::{AlternatingModel, DriveWay};
use super::solve::parted;
use super::system::Answers;
use crate::magnetic::equations::Equations;
use crate::magnetic::potential::gradients;
use crate::{ElectroError, MU_0};
use kangal_field::vec3::{dot, norm, V3};
use kangal_linsolve::c64;
use std::f64::consts::{PI, TAU};

/// The most of a section that round wires can fill: six around each.
pub const DENSEST: f64 = 0.906_899_682_117_108_9;

/// The round wire a coil is wound of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundWire {
    /// mm, of the metal of one strand.
    pub diameter: f64,
    /// Side by side in each turn, insulated from each other.
    pub strands: f64,
    /// S/mm.
    pub conductivity: f64,
}

impl RoundWire {
    /// mm², of the metal of one turn.
    pub fn section(&self) -> f64 {
        self.strands * PI * self.diameter * self.diameter / 4.0
    }

    /// Its radius over the depth of the skin.
    fn thickness(&self, frequency: f64) -> f64 {
        0.5 * self.diameter / skin_depth(frequency, 1.0, self.conductivity)
    }

    /// The resistance of a strand alone over that with steady current.
    pub fn crowding(&self, frequency: f64) -> f64 {
        1.0 + crowding(self.thickness(frequency))
    }

    /// W in a mm³ of its metal in an effective flux density of 1 V·s/mm²
    /// across it.
    pub fn drawn(&self, frequency: f64) -> f64 {
        2.0 * TAU * frequency / MU_0 * taken(self.thickness(frequency))
    }
}

/// `z² / t2` and `t1`, where `J1(z) / J0(z) = z / t1` and `t1 = 2 - z² / t2`,
/// `z = (1 - j) x`: the continued fraction of the quotient, from its end on.
fn fraction(x: f64) -> [c64; 2] {
    let square = c64::new(0.0, -2.0 * x * x);
    let terms = 20 + (2.0 * x) as usize;
    let mut t = c64::new(2.0 * terms as f64, 0.0);
    for n in (2..terms).rev() {
        t = c64::new(2.0 * n as f64, 0.0) - square / t;
    }
    let rest = square / t;
    [rest, c64::new(2.0, 0.0) - rest]
}

/// By how much a round wire of the radius `x` skins resists more, as a part.
fn crowding(x: f64) -> f64 {
    // k a J0 / 2 J1 = t1 / 2.
    -0.5 * fraction(x)[0].re
}

/// `-Im(J2 / J0)`: how much a round wire takes out of a field that swings.
fn taken(x: f64) -> f64 {
    // J2 / J0 = 2 J1 / (z J0) - 1 = (2 - t1) / t1.
    let [rest, first] = fraction(x);
    -(rest / first).im
}

/// What the wires of the coils lose beyond the heat of steady currents.
pub(super) struct WireLoss {
    /// W/mm³ by element.
    pub heat: Vec<f64>,
    /// Ω by rows, in the order of the drives.
    pub resistance: Vec<Vec<f64>>,
}

/// One coil with a known wire.
struct Coil<'a> {
    drive: usize,
    wire: RoundWire,
    turns: f64,
    density: &'a [(u32, V3)],
}

/// The parts of a flux density across and along the unit vector `along`.
fn split(b: [V3; 2], along: V3) -> [[V3; 2]; 2] {
    let own = b.map(|b| {
        let part = dot(b, along);
        along.map(|v| part * v)
    });
    let across = [0, 1].map(|i| std::array::from_fn(|k| b[i][k] - own[i][k]));
    [across, own]
}

impl WireLoss {
    /// The impedances with the resistance of these losses.
    pub fn add_to(&self, impedance: &mut [Vec<c64>]) {
        for (row, more) in impedance.iter_mut().zip(&self.resistance) {
            for (z, more) in row.iter_mut().zip(more) {
                z.re += more;
            }
        }
    }

    /// `None` when no coil tells its wire.
    pub fn of(
        model: &AlternatingModel,
        equations: &Equations,
        answers: &Answers,
    ) -> Result<Option<WireLoss>, ElectroError> {
        let coils = model.drives.iter().enumerate().filter_map(|(drive, d)| {
            let DriveWay::Wound {
                turns,
                density,
                wire: Some(wire),
            } = &d.way
            else {
                return None;
            };
            Some(Coil {
                drive,
                wire: *wire,
                turns: *turns,
                density,
            })
        });
        let coils: Vec<Coil> = coils.collect();
        if coils.is_empty() {
            return Ok(None);
        }
        let potential: Vec<[Vec<f64>; 2]> = answers.potential.iter().map(|a| parted(a)).collect();
        let count = model.drives.len();
        let mut out = WireLoss {
            heat: vec![0.0; model.mesh.tets.len()],
            resistance: vec![vec![0.0; count]; count],
        };
        for coil in &coils {
            out.add(model, equations, &potential, coil)?;
        }
        Ok(Some(out))
    }

    fn add(
        &mut self,
        model: &AlternatingModel,
        equations: &Equations,
        potential: &[[Vec<f64>; 2]],
        coil: &Coil,
    ) -> Result<(), ElectroError> {
        let Coil { wire, turns, .. } = coil;
        let x = wire.thickness(model.frequency);
        let more = crowding(x) / (wire.conductivity * wire.section());
        // W/mm³ of metal in a flux density of 1 V·s/mm² along it.
        let drawn = model.turning() / MU_0 * taken(x);
        for (t, j) in coil.density {
            let t = *t as usize;
            let size = norm(*j);
            if size == 0.0 {
                continue;
            }
            let along = j.map(|v| v / size);
            let (g, volume) = gradients(model.mesh, t)?;
            // Of all turns in 1 mm² of the section.
            let metal = turns * wire.section() * size;
            // Its own current, by length of all wires.
            let own = more * turns * size;
            let current = model.drives[coil.drive].current.norm_sqr();
            self.heat[t] += own * current;
            self.resistance[coil.drive][coil.drive] += own * volume;
            for (l, w) in equations.rule() {
                let of: Vec<[[V3; 2]; 2]> = (potential.iter())
                    .map(|a| split([0, 1].map(|p| equations.flux_at(t, &g, l, &a[p])), along))
                    .collect();
                // The mean over time of the product of two fields.
                let both = |a: &[[V3; 2]; 2], b: &[[V3; 2]; 2]| {
                    let part = |i: usize| dot(a[i][0], b[i][0]) + dot(a[i][1], b[i][1]);
                    w * metal * drawn * (2.0 * part(0) + part(1))
                };
                for (k, a) in of.iter().enumerate() {
                    for (m, b) in of.iter().enumerate() {
                        self.resistance[k][m] += volume * both(a, b);
                    }
                }
                let mut whole = [[[0.0; 3]; 2]; 2];
                for (d, b) in model.drives.iter().zip(&of) {
                    for (whole, b) in whole.iter_mut().zip(b) {
                        for k in 0..3 {
                            let now = d.current * c64::new(b[0][k], b[1][k]);
                            whole[0][k] += now.re;
                            whole[1][k] += now.im;
                        }
                    }
                }
                self.heat[t] += both(&whole, &whole);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long way below the skin and a long way above it, where Bessel's
    /// functions are powers and exponentials.
    #[test]
    fn a_thin_and_a_thick_wire_follow_their_limits() {
        let near = |a: f64, b: f64, part: f64| {
            assert!((a / b - 1.0).abs() < part, "{a} for {b}");
        };
        let x = 0.1f64;
        near(crowding(x), x.powi(4) / 48.0, 1e-3);
        near(taken(x), x * x / 4.0, 1e-3);
        for x in [15.0, 40.0, 400.0] {
            near(1.0 + crowding(x), 0.5 * x + 0.25 + 3.0 / (32.0 * x), 1e-4);
            // J2/J0 = 2 J1/(z J0) - 1, and J1/J0 tends to -j.
            near(taken(x), 1.0 / x - 1.0 / (2.0 * x * x), 0.02 / x);
        }
    }

    /// Against the series of J0 and J1, for a wire of two skins' radius.
    #[test]
    fn the_fraction_is_the_quotient_of_the_series() {
        let z = c64::new(2.0, -2.0);
        let square = z * z / 4.0;
        let (mut zero, mut one) = (c64::new(1.0, 0.0), z / 2.0);
        let (mut a, mut b) = (zero, one);
        for k in 1..40 {
            let k = f64::from(k);
            a = -(a * square) / (k * k);
            b = -(b * square) / (k * (k + 1.0));
            zero += a;
            one += b;
        }
        let skin = (z * zero / (one * 2.0)).re - 1.0;
        let near = (one * 2.0 / (z * zero)).im;
        assert!((crowding(2.0) - skin).abs() < 1e-12, "{skin}");
        assert!((taken(2.0) + near).abs() < 1e-12, "{near}");
    }
}
