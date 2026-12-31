// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws of special materials, each behind [`PointLaw`]: what one point
//! answers to one step. No documents, no meshes, no window. Design:
//! `docs/design/special-laws.md`.
//!
//! Units: mm, N, MPa, seconds, kelvin. Creep speaks of hours in its numbers.
//! Stresses and strains in the order `xx yy zz yz xz xy`, engineering shear.

mod alloy;
mod apart;
mod breaking;
mod breaks;
mod cracking;
mod creeping;
mod direction;
mod drifting;
mod flow;
mod foam;
mod friction;
mod heated;
mod holes;
mod iron;
mod pulls;
mod radial;
mod root;
mod seal;
mod six;
mod small;
mod solder;

#[cfg(test)]
mod crushing_tests;
#[cfg(test)]
mod tests;

pub use alloy::Alloy;
pub use apart::CurvesApart;
pub use breaking::{BreakRule, Breaking};
pub use breaks::{ConcreteStrength, GlassStrength, WoodStrength};
pub use cracking::{longest_element, Cracking};
pub use creeping::{Staged, ThirdStage};
pub use direction::ByDirection;
pub use drifting::{Drifting, Middle, MIDDLES};
pub use flow::Flow;
pub use foam::{Foam, FoamAllRound};
pub use friction::Friction;
pub use heated::Heated;
pub use holes::Holes;
pub use iron::CastIron;
pub use kangal_fe::nonlinear::point::PointLaw;
pub use seal::{Back, Seal};
pub use solder::Solder;

/// The shear and the bulk modulus of a body without strain, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moduli {
    pub shear: f64,
    pub bulk: f64,
}

impl Moduli {
    pub fn new(young: f64, poisson: f64) -> Moduli {
        Moduli {
            shear: young / (2.0 * (1.0 + poisson)),
            bulk: young / (3.0 * (1.0 - 2.0 * poisson)),
        }
    }
}

/// Are all of them finite and above zero?
fn positive(all: &[f64]) -> bool {
    all.iter().all(|v| *v > 0.0 && v.is_finite())
}

/// Are all of them finite and not below zero?
fn not_negative(all: &[f64]) -> bool {
    all.iter().all(|v| *v >= 0.0 && v.is_finite())
}

/// `R`, J/(mol K).
const GAS: f64 = 8.314_462_618;
