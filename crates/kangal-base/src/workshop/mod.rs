// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a workshop writes down of its sheets, and a part takes from it
//! (docs/design/manufacturability.md, "The tables of a shop"): the bends it
//! measured and the gauges it has in stock. A shop and a part hold the same
//! rows, so the notion of them is here, below both.

mod bend;
pub mod bent;
mod between;
pub mod cutting;
mod punch;
mod strip;
#[cfg(test)]
mod tests;

pub use bend::{allowance, set_back, BendRow, Flaw, Legs, Remark, Way, FACTOR_HIGH, FACTOR_MOST};
pub use between::{factor, Between, Found, Missing};
pub use punch::{Punch, StampForm};
pub use strip::{Strip, Tried};

use serde::{Deserialize, Serialize};

/// The version of the file of a shop (`.kshop`). Here, below the shop itself:
/// whoever is about to write over such a file asks for it.
pub const SHOP_VERSION: u64 = 1;

/// A thickness of a material in stock, with what goes with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Gauge {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// mm
    pub thickness: f64,
    /// The inside radii this shop bends it to, mm; the usual one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub radii: Vec<f64>,
    /// The sheets it comes in, mm by mm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<[f64; 2]>,
}

impl Gauge {
    pub fn is_sound(&self) -> bool {
        let good = |v: &f64| v.is_finite() && *v > 0.0;
        good(&self.thickness)
            && self.radii.iter().all(good)
            && self.sheets.iter().flatten().all(good)
    }
}
