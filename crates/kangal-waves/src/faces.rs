// SPDX-License-Identifier: AGPL-3.0-or-later
//! What faces of metal and thin sheets do to a wave, as a resistance or an
//! admittance of a square of them. Design: `docs/design/waves.md`, "Faces".

use crate::vector::{J, ONE};
use crate::Z0;
use faer::c64;
use std::f64::consts::PI;

/// How many times more is lost on a rough metal than on a smooth one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Roughness {
    /// The same at every frequency; 1: smooth.
    Times(f64),
    /// Its height, mm (the root of the mean square): grooves the current
    /// follows, twice the loss at most (E. Hammerstad, O. Jensen, IEEE MTT-S
    /// 1980).
    Height(f64),
    /// Balls on a flat face with this radius, mm, and their area over that of
    /// the face (P. G. Huray, The Foundations of Signal Integrity, 2010).
    Balls { radius: f64, share: f64 },
}

impl Roughness {
    /// `depth`: of the skin, mm.
    pub fn factor(&self, depth: f64) -> f64 {
        match *self {
            Roughness::Times(t) => t,
            Roughness::Height(h) => 1.0 + 2.0 / PI * (1.4 * (h / depth).powi(2)).atan(),
            Roughness::Balls { radius, share } => {
                let thin = depth / radius;
                1.0 + 1.5 * share / (1.0 + thin + 0.5 * thin * thin)
            }
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        let good = |v: f64| v >= 0.0 && v.is_finite();
        match *self {
            Roughness::Times(t) => t > 0.0 && t.is_finite(),
            Roughness::Height(h) => good(h),
            Roughness::Balls { radius, share } => radius > 0.0 && good(radius) && good(share),
        }
    }
}

/// A metal by its values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Conducts {
    /// ohm mm.
    pub resistivity: f64,
    pub permeability: f64,
}

impl Conducts {
    /// How deep the current goes, mm.
    pub fn skin_depth(&self, k: f64) -> f64 {
        (2.0 * self.resistivity / (k * Z0 * self.permeability)).sqrt()
    }

    /// `(1 + j) / δ`: how a field falls off in it.
    fn falls(&self, k: f64) -> c64 {
        (ONE + J) / self.skin_depth(k)
    }

    /// ohm, of a square of thick metal.
    pub fn impedance(&self, k: f64) -> c64 {
        self.falls(k) * self.resistivity
    }

    /// ohm, seen on a coat of it with `thickness` over what has `below`.
    pub(crate) fn over(&self, thickness: f64, below: c64, k: f64) -> c64 {
        let own = self.impedance(k);
        let turned = tanh(self.falls(k) * thickness);
        own * (below + own * turned) / (own + below * turned)
    }

    pub(crate) fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        good(self.resistivity) && good(self.permeability)
    }
}

/// Also of large numbers.
fn tanh(z: c64) -> c64 {
    let back = (z * -2.0).exp();
    (ONE - back) / (ONE + back)
}

/// A sheet far thinner than anything else in the model. The electric field
/// along it is the same on both sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    /// ohm, of a square.
    Resisting(f64),
    /// Metal, mm thick. What it lets through is right up to a third of the
    /// depth of the skin, what it takes in at any thickness.
    Foil { metal: Conducts, thickness: f64 },
    /// Parts of a circuit spread over the face: ohm, H and F; what is not
    /// there is `None`. `length`: from one conductor to the other over the
    /// width of the face.
    Parts {
        resistance: Option<f64>,
        inductance: Option<f64>,
        capacitance: Option<f64>,
        /// Else side by side.
        in_a_row: bool,
        length: f64,
    },
}

impl Sheet {
    /// 1/ohm, of a square, for the currents on both sides together.
    pub fn admittance(&self, k: f64) -> c64 {
        match *self {
            Sheet::Resisting(r) => ONE / r,
            Sheet::Foil { metal, thickness } => {
                let turned = tanh(metal.falls(k) * (0.5 * thickness));
                turned * 2.0 / metal.impedance(k)
            }
            Sheet::Parts {
                resistance,
                inductance,
                capacitance,
                in_a_row,
                length,
            } => {
                let turning = J * (k * crate::LIGHT);
                let own = [
                    resistance.map(|r| ONE * r),
                    inductance.map(|l| turning * l),
                    capacitance.map(|c| ONE / (turning * c)),
                ];
                let own = own.into_iter().flatten();
                let whole: c64 = match in_a_row {
                    true => ONE / own.sum::<c64>(),
                    false => own.map(|z| ONE / z).sum(),
                };
                whole * length
            }
        }
    }

    /// Parts of a circuit with another length over their width; any other
    /// sheet as it is.
    pub fn with_length(mut self, over_width: f64) -> Sheet {
        if let Sheet::Parts { length, .. } = &mut self {
            *length = over_width;
        }
        self
    }

    /// Does it let through what was computed? Not a foil about as thick as the
    /// skin or thicker.
    pub fn is_thin(&self, k: f64) -> bool {
        match *self {
            Sheet::Foil { metal, thickness } => thickness <= metal.skin_depth(k) / 3.0,
            _ => true,
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        match *self {
            Sheet::Resisting(r) => good(r),
            Sheet::Foil { metal, thickness } => metal.is_usable() && good(thickness),
            Sheet::Parts {
                resistance,
                inductance,
                capacitance,
                length,
                ..
            } => {
                let all = [resistance, inductance, capacitance];
                all.iter().flatten().all(|v| good(*v)) && all != [None; 3] && good(length)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{wave_number, LIGHT};

    /// 5.8e7 S/m.
    const COPPER: Conducts = Conducts {
        resistivity: 1.0 / 5.8e4,
        permeability: 1.0,
    };

    #[track_caller]
    fn close(value: f64, wanted: f64, off: f64) {
        assert!((value - wanted).abs() <= off, "{value} is not {wanted}");
    }

    #[test]
    fn rough_copper_loses_more_the_thinner_its_skin() {
        for (f, height, balls) in [
            (1e9, 1.19749, 1.21561),
            (1e10, 1.80750, 1.93892),
            (1e11, 1.98015, 2.99295),
        ] {
            let depth = COPPER.skin_depth(wave_number(f));
            close(Roughness::Height(1e-3).factor(depth), height, 1e-5);
            let own = Roughness::Balls {
                radius: 5e-4,
                share: 2.0,
            };
            close(own.factor(depth), balls, 1e-5);
        }
    }

    /// A wave straight at a foil in empty space: what goes through and what
    /// is taken in, at 1 GHz with a skin of 2.09 µm.
    #[test]
    fn a_thin_foil_lets_a_little_through() {
        let k = wave_number(1e9);
        close(COPPER.skin_depth(k), 2.08981e-3, 1e-8);
        let foil = |thickness| Sheet::Foil {
            metal: COPPER,
            thickness,
        };
        let y = foil(1e-4).admittance(k) * Z0;
        let through = (ONE * 2.0 / (ONE * 2.0 + y)).norm();
        close(20.0 * through.log10(), -60.7765, 2e-3);
        // Half of the wave's field squared times the admittance.
        close(y.re * through * through, 1.82729e-3, 1e-7);
        assert!(foil(1e-4).is_thin(k) && !foil(1e-2).is_thin(k));
        // Thick: what both sides of thick metal take together.
        let thick = foil(1.0).admittance(k) * COPPER.impedance(k);
        assert!((thick - ONE * 2.0).norm() < 1e-12);
    }

    #[test]
    fn a_coat_is_what_is_below_when_thin_and_itself_when_thick() {
        let k = wave_number(1e9);
        let nickel = Conducts {
            resistivity: 7e-5,
            permeability: 5.0,
        };
        let below = COPPER.impedance(k);
        let off = |t: f64, wanted: c64| (nickel.over(t, below, k) - wanted).norm() / wanted.norm();
        assert!(off(1e-9, below) < 1e-4);
        assert!(off(0.1, nickel.impedance(k)) < 1e-9);
        // A coat of the same metal changes nothing.
        assert!((COPPER.over(1e-3, below, k) - below).norm() < 1e-15);
    }

    #[test]
    fn parts_of_a_circuit_spread_over_a_face() {
        // 1 rad/ns; the face is twice as long as it is wide.
        let k = 1e9 / LIGHT;
        let parts = |in_a_row| Sheet::Parts {
            resistance: Some(50.0),
            inductance: Some(1e-8),
            capacitance: Some(1e-10),
            in_a_row,
            length: 2.0,
        };
        // In a row 50 + 10j - 10j, side by side 0.02 - 0.1j + 0.1j.
        assert!((parts(true).admittance(k) - ONE * 0.04).norm() < 1e-12);
        assert!((parts(false).admittance(k) - ONE * 0.04).norm() < 1e-12);
        assert!(parts(true).is_usable());
        assert!(!Sheet::Resisting(0.0).is_usable());
    }
}
