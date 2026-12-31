// SPDX-License-Identifier: AGPL-3.0-or-later
//! When a gap filled with gas starts to conduct (docs/design/electro.md,
//! "When a gas gap starts"): not where the field is highest counts, but how
//! many electrons a first one becomes on its way along a line of the field.
//!
//! Air: B. Korthauer, O. Sefl, C. M. Franck, J. Biela, Journal of Physics D
//! 58 (2025) 235203, equations 1 to 11. Other gases by two constants after
//! F. Paschen and J. S. Townsend. Lengths are in mm and fields in V/mm here;
//! the laws are in cm, kV/cm and bar.

mod start;

pub use start::{along, even_gap, Start};

/// V/mm in a kV/cm, and mm in a cm.
const KV_CM: f64 = 100.0;
const CM: f64 = 10.0;
/// kPa in a bar.
const KPA: f64 = 100.0;
/// K: the laws hold at this temperature; at others the density counts.
const WARM: f64 = 293.15;
/// kV/cm and bar: below this field air takes away more electrons than it
/// makes, and above that the law was not looked at.
const AIR: [f64; 2] = [25.199_789_356_661_67, 400.0];

/// What fills a gap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gas {
    /// Dry air.
    Air,
    /// `α = A p e^(-B p / E)`: A in 1/(kPa cm), B in V/(kPa cm), and how many
    /// electrons the electrode gives back for each that comes in.
    Typed { a: f64, b: f64, back: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filling {
    pub gas: Gas,
    /// bar, absolute.
    pub pressure: f64,
    /// K.
    pub temperature: f64,
}

impl Filling {
    /// bar: the pressure that has its density at 20 °C.
    fn density(&self) -> f64 {
        self.pressure * WARM / self.temperature
    }

    pub fn is_usable(&self) -> bool {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let gas = match self.gas {
            Gas::Air => true,
            Gas::Typed { a, b, back } => good(a) && good(b) && good(back),
        };
        gas && good(self.pressure) && good(self.temperature)
    }

    /// 1/mm: how fast electrons grow in number in a field of `field` V/mm;
    /// below 0 they are taken away.
    pub fn grows(&self, field: f64) -> f64 {
        let (e, p) = (field / KV_CM, self.density());
        let per_cm = match self.gas {
            _ if !(e > 0.0) => 0.0,
            Gas::Air => air(e, p),
            Gas::Typed { a, b, .. } => {
                let kpa = KPA * p;
                a * kpa * (-b * kpa / (1e3 * e)).exp()
            }
        };
        per_cm / CM
    }

    /// The growth, as a power of e, a way of `long` mm needs so that the
    /// current feeds itself.
    pub fn needs(&self, long: f64) -> f64 {
        match self.gas {
            Gas::Air => air_needs(long / CM, self.density()),
            Gas::Typed { back, .. } => (1.0 + 1.0 / back).ln(),
        }
    }

    /// V/mm: the fields the law holds between.
    pub fn holds(&self) -> [f64; 2] {
        let p = self.density();
        match self.gas {
            Gas::Air => AIR.map(|e| e * p * KV_CM),
            Gas::Typed { b, .. } => [1e-3, 1e2].map(|part| part * b * p * KPA / CM),
        }
    }
}

/// 1/cm, of kV/cm and bar.
fn air(e: f64, p: f64) -> f64 {
    let taken = 1.05 * 2.3 * 24.2 * (-(e - 24.2 * p) / (500.0 * p)).exp();
    p * (9100.0 * (-255.0 * p / e).exp() + 2.3 * e / p - taken)
}

/// kV/cm at which an even gap of `long` cm breaks through at 1 bar, as
/// measured.
fn even_breaks(long: f64) -> f64 {
    let x = (long / 100.0).ln();
    let volts = (14.6 - x * (0.1245 + x * (0.023055 + x * 0.002935))).exp();
    (1e-5 * volts).min(820.0)
}

fn air_needs(long: f64, p: f64) -> f64 {
    let e = even_breaks(long);
    let lost = 8.0 * p;
    let own = air(e, p);
    // What comes back to the electrode: light through the gas, and ions.
    let light = match own > lost {
        true => 1.5e-3 / (1.0 - lost / own) * (-lost * long).exp(),
        false => 0.0,
    };
    let back = light + 0.9 * (-1780.0 / e).exp();
    // Or one crowd of electrons is enough by its own charge.
    (18.4 + long.ln()).min(-back.max(1e-300).ln())
}

/// V at which an even gap breaks through: `product` is its pressure times its
/// length, kPa cm, the constants as in [`Gas::Typed`]. `None` left of where
/// the law has an answer.
pub fn paschen(a: f64, b: f64, back: f64, product: f64) -> Option<f64> {
    let below = (a * product).ln() - (1.0 + 1.0 / back).ln().ln();
    (below > 0.0).then(|| b * product / below)
}

/// The least voltage of any gap, V, and the kPa cm it is at.
pub fn paschen_least(a: f64, b: f64, back: f64) -> [f64; 2] {
    let at = std::f64::consts::E * (1.0 + 1.0 / back).ln() / a;
    [b * at, at]
}

#[cfg(test)]
mod tests;
