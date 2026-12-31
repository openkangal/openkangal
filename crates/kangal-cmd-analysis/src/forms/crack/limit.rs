// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the material of a body says of cracks, as the engine takes it.

use super::why;
use crate::engines::BodyOf;
use kangal_analysis::AnalysisError;
use kangal_crack::growth::{Law, Rate, Threshold};
use kangal_crack::{Limit, Strength};

/// A crack at a face less deep than this, mm, grows from smaller cycles
/// than the threshold says: the rules of the American Bureau of Shipping
/// (2022), section 5, allow no more than that of a high load ratio.
const SHORT: f64 = 1.0;

fn data(body: &BodyOf) -> Result<kangal_matdata::Material, AnalysisError> {
    let own = body.material.as_ref();
    let own = own.ok_or_else(|| why(format!("{} has no material", body.name)))?;
    Ok(own.full_data())
}

/// Toughness and strength at `kelvin`. Without both strengths the toughness
/// alone is looked at, which the result says.
pub(super) fn limit(body: &BodyOf, kelvin: f64) -> Result<Limit, AnalysisError> {
    let m = data(body)?;
    let toughness = m.fracture_toughness_at(kelvin);
    let strength = || {
        let own = Strength {
            yields: m.yield_strength_at(kelvin).ok()?,
            tensile: m.tensile_strength_at(kelvin).ok()?,
            young: m.isotropic_at(kelvin).ok()?.0,
        };
        (own.tensile > own.yields).then_some(own)
    };
    Ok(Limit {
        toughness: toughness.map_err(|e| why(format!("{}: {e}", m.name)))?,
        strength: strength(),
    })
}

/// How a crack `depth` deep grows in it.
pub(super) fn law(
    body: &BodyOf,
    kelvin: f64,
    depth: f64,
    held_open: bool,
) -> Result<Law, AnalysisError> {
    let m = data(body)?;
    let own = m.crack_growth_at(kelvin);
    let own = own.map_err(|e| why(format!("{}: {e}", m.name)))?;
    let at_zero = match depth < SHORT {
        true => own.least_threshold,
        false => own.threshold,
    };
    Ok(Law {
        rate: Rate::Paris {
            factor: own.factor,
            exponent: own.exponent,
            ratio_weight: own.ratio_weight,
        },
        threshold: Threshold {
            at_zero,
            least: own.least_threshold,
        },
        counts_closing: held_open,
    })
}
