// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a material says of cracks as plain numbers at a temperature
//! (docs/design/cracks.md, "Growth").

use crate::error::{DataError, PropertyError};
use crate::material::Material;
use crate::property::Property;
use crate::slot::Slot;
use crate::unit::Dimension;

/// The law of Paris for mm and MPa·√mm, with Walker's weight of the load
/// ratio and the threshold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrackGrowthAt {
    /// mm per cycle at a range of 1 MPa·√mm.
    pub factor: f64,
    pub exponent: f64,
    pub ratio_weight: Option<f64>,
    /// MPa·√mm at load ratios up to 0 and from 0.5 on; 0: every cycle counts.
    pub threshold: f64,
    pub least_threshold: f64,
}

/// `MPa·√m` in `MPa·√mm`, and mm in a metre.
const ROOT_OF_METRE: f64 = 31.622_776_601_683_793;
const METRE: f64 = 1e3;

impl Material {
    pub fn crack_growth_at(&self, t: f64) -> Result<CrackGrowthAt, PropertyError> {
        let exponent = self.positive_part(Slot::CrackGrowthExponent, t)?;
        let factor = self.positive_part(Slot::CrackGrowthFactor, t)?;
        let threshold = |slot: Slot| match self.slot(slot) {
            Some(v) => (v.non_negative_at(t, Dimension::Toughness).map(Some))
                .map_err(|e| e.of(Property::CrackGrowth)),
            None => Ok(None),
        };
        let at_zero = threshold(Slot::CrackThreshold)?.unwrap_or(0.0);
        let least = threshold(Slot::CrackLeastThreshold)?.unwrap_or(at_zero);
        if least > at_zero {
            let why = DataError::ThresholdRises;
            return Err(why.of(Property::CrackGrowth));
        }
        Ok(CrackGrowthAt {
            factor: METRE * factor / ROOT_OF_METRE.powf(exponent),
            exponent,
            ratio_weight: match self.slot(Slot::CrackRatioWeight) {
                Some(_) => Some(self.share_part(Slot::CrackRatioWeight, t)?),
                None => None,
            },
            threshold: at_zero,
            least_threshold: least,
        })
    }
}
