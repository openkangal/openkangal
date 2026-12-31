// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cell from its layers (docs/design/batteries.md, "From the layers"): one
//! round particle stands for each electrode, and the salt in the electrolyte
//! moves through both and the separator between them. That is the single
//! particle model with electrolyte of S. G. Marquis et al., J. Electrochem.
//! Soc. 166 (2019) A3693: what is left of the full porous electrodes when
//! the current is small enough that all particles of an electrode work
//! alike.

mod draw;
mod electrolyte;
mod particle;

pub use draw::{as_circuit, draw, Drawn, Point};

use crate::error::BatteryError;
use crate::open;

/// C/mol, J/(mol K).
pub(crate) const FARADAY: f64 = 96_485.332;
pub(crate) const GAS: f64 = 8.314_463;
/// The constants were measured at this temperature, K.
pub const MEASURED_AT: f64 = 298.15;

/// One electrode; m, mol, S, s.
#[derive(Clone, Copy, Debug)]
pub struct Electrode {
    pub thickness: f64,
    /// Of its particles.
    pub radius: f64,
    /// The parts of its volume that hold lithium, and that are electrolyte.
    pub active: f64,
    pub pores: f64,
    /// Places for lithium, mol/m³ of its particles.
    pub places: f64,
    /// Of lithium in them, m²/s.
    pub diffusion: f64,
    /// S/m.
    pub conducts: f64,
    /// Of the reaction at the surface, (A/m²)(m³/mol)^1.5, and J/mol.
    pub rate: f64,
    pub activation: f64,
    /// V against lithium over the share of its places that is filled.
    pub open: fn(f64) -> f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Layers {
    pub negative: Electrode,
    pub positive: Electrode,
    /// Thickness, m, and pores of the separator.
    pub separator: [f64; 2],
    /// m² of electrodes that face each other.
    pub area: f64,
    /// mol/m³ of salt.
    pub salt: f64,
    /// The part of the current its positive ions carry.
    pub transference: f64,
    /// ohm of foils, tabs and joints.
    pub contacts: f64,
    /// V.
    pub lowest: f64,
    pub highest: f64,
}

/// The shares of the places filled in both electrodes, negative first.
pub type Filled = [f64; 2];

impl Electrode {
    /// The charge it can hold for each m², C.
    fn holds(&self) -> f64 {
        FARADAY * self.active * self.thickness * self.places
    }

    /// m² of particle surface in each m³.
    fn surface(&self) -> f64 {
        3.0 * self.active / self.radius
    }

    fn is_sound(&self) -> bool {
        let above = [
            self.thickness,
            self.radius,
            self.active,
            self.pores,
            self.places,
            self.diffusion,
            self.conducts,
            self.rate,
        ];
        above.iter().all(|v| v.is_finite() && *v > 0.0) && self.active + self.pores <= 1.0 + 1e-9
    }
}

impl Layers {
    /// The cell of C.-H. Chen et al., J. Electrochem. Soc. 167 (2020)
    /// 080534: 5 Ah, graphite with silicon oxide and a nickel-rich oxide.
    pub fn published() -> Layers {
        Layers {
            negative: Electrode {
                thickness: 85.2e-6,
                radius: 5.86e-6,
                active: 0.75,
                pores: 0.25,
                places: 33133.0,
                diffusion: 3.3e-14,
                conducts: 215.0,
                rate: 6.48e-7,
                activation: 35000.0,
                open: open::graphite_silicon,
            },
            positive: Electrode {
                thickness: 75.6e-6,
                radius: 5.22e-6,
                active: 0.665,
                pores: 0.335,
                places: 63104.0,
                diffusion: 4e-15,
                conducts: 0.18,
                rate: 3.42e-6,
                activation: 17800.0,
                open: open::nickel_rich,
            },
            separator: [12e-6, 0.47],
            area: 0.1027,
            salt: 1000.0,
            transference: 0.2594,
            contacts: 0.0,
            lowest: 2.5,
            highest: 4.2,
        }
    }

    pub(crate) fn check(&self) -> Result<(), BatteryError> {
        let above = [
            self.separator[0],
            self.separator[1],
            self.area,
            self.salt,
            self.lowest,
        ];
        let sound = self.negative.is_sound()
            && self.positive.is_sound()
            && above.iter().all(|v| v.is_finite() && *v > 0.0)
            && self.separator[1] <= 1.0
            && (0.0..1.0).contains(&self.transference)
            && self.contacts.is_finite()
            && self.contacts >= 0.0
            && self.highest > self.lowest;
        match sound {
            true => Ok(()),
            false => BatteryError::input(
                "every layer needs a thickness, pores and constants above zero; what holds \
                 lithium and the pores cannot be more than the whole layer",
            ),
        }
    }

    /// The open voltage with the shares `filled`, V.
    pub fn open(&self, [x, y]: Filled) -> f64 {
        (self.positive.open)(y) - (self.negative.open)(x)
    }

    /// The shares filled at the lowest and at the highest voltage at rest.
    ///
    /// The lithium that can move is that of the published cell for the same
    /// electrodes: at its lowest voltage its negative electrode is as empty
    /// and its positive one as full as there.
    pub fn ends(&self) -> Result<[Filled; 2], BatteryError> {
        self.check()?;
        let made = empty();
        let [n, p] = [self.negative.holds(), self.positive.holds()];
        // A charge q, C/m², from the state as made on fills the negative.
        let at = |q: f64| [made[0] + q / n, made[1] - q / p];
        let most = (0.995 - made[0]) * n;
        let most = most.min((made[1] - 0.01) * p);
        let find = |volts: f64| {
            let (mut low, mut high) = (-0.9 * made[0] * n, most);
            if self.open(at(high)) < volts || self.open(at(low)) > volts {
                return None;
            }
            for _ in 0..80 {
                let middle = 0.5 * (low + high);
                if self.open(at(middle)) < volts {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            Some(at(0.5 * (low + high)))
        };
        let none = |volts: f64| {
            BatteryError::Outside(format!(
                "with these layers the cell never has {volts} V at rest: the negative electrode \
                 is full or the positive one empty before. A thicker negative electrode, or a \
                 lower voltage, helps"
            ))
        };
        let [low, high] = [self.lowest, self.highest].map(|v| find(v).ok_or_else(|| none(v)));
        Ok([low?, high?])
    }

    /// Ah between its voltages at rest.
    pub fn capacity(&self) -> Result<f64, BatteryError> {
        let [low, high] = self.ends()?;
        Ok(self.area * self.negative.holds() * (high[0] - low[0]) / crate::HOUR)
    }
}

/// The shares filled in the published cell at 2.5 V.
fn empty() -> Filled {
    let at = |x: f64| [x, open::FULL[1] + (open::FULL[0] - x) / open::PLACES];
    let volts = |[x, y]: Filled| open::nickel_rich(y) - open::graphite_silicon(x);
    let (mut low, mut high) = (1e-3, 0.4);
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        if volts(at(middle)) < 2.5 {
            low = middle;
        } else {
            high = middle;
        }
    }
    at(0.5 * (low + high))
}

/// Of the salt in the solvent at 25 °C, `c` in mol/m³: A. Nyman et al.,
/// Electrochim. Acta 53 (2008) 6356. m²/s and S/m.
pub(crate) fn salt_diffusion(c: f64) -> f64 {
    let c = c / 1000.0;
    8.794e-11 * c * c - 3.972e-10 * c + 4.862e-10
}

pub(crate) fn salt_conducts(c: f64) -> f64 {
    let c = c / 1000.0;
    0.1297 * c.powi(3) - 2.51 * c.powf(1.5) + 3.329 * c
}

/// Solves `low[i] x[i-1] + mid[i] x[i] + high[i] x[i+1] = right[i]`.
pub(crate) fn three(low: &[f64], mid: &mut [f64], high: &[f64], right: &mut [f64]) {
    let n = mid.len();
    for i in 1..n {
        let m = low[i] / mid[i - 1];
        mid[i] -= m * high[i - 1];
        right[i] -= m * right[i - 1];
    }
    right[n - 1] /= mid[n - 1];
    for i in (0..n - 1).rev() {
        right[i] = (right[i] - high[i] * right[i + 1]) / mid[i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_published_layers_hold_5_ah() {
        let l = Layers::published();
        let [low, high] = l.ends().unwrap();
        assert!((high[0] - open::FULL[0]).abs() < 0.02, "{high:?}");
        assert!((l.open(low) - 2.5).abs() < 1e-9 && (l.open(high) - 4.2).abs() < 1e-9);
        let capacity = l.capacity().unwrap();
        // Nominal 5 Ah; from 4.2 V to 2.5 V at rest it is a little more.
        assert!((5.0..5.25).contains(&capacity), "{capacity} Ah");
        // Less graphite is full before 4.2 V.
        let mut thin = l;
        thin.negative.thickness *= 0.8;
        assert!(thin.ends().is_err());
        let mut solid = l;
        solid.positive.pores = 0.5;
        assert!(solid.ends().is_err());
    }
}
