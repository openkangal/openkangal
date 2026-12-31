// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strength along the material axes as plain numbers at a temperature
//! (docs/design/material-data.md, "Strength by direction").

use crate::error::{DataError, PropertyError};
use crate::material::Material;
use crate::property::Property;
use crate::slot::Slot;

/// Strengths in MPa, each as a positive number; `None` where the material
/// says nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StrengthAlongAt {
    /// Pulled along x, y, z.
    pub pull: [Option<f64>; 3],
    /// Pressed along x, y, z.
    pub push: [Option<f64>; 3],
    /// Sheared in the planes yz, xz, xy.
    pub shear: [Option<f64>; 3],
}

impl Material {
    /// Refused when none is given, or when one that is given has no value at
    /// `t` kelvin.
    pub fn strength_along_at(&self, t: f64) -> Result<StrengthAlongAt, PropertyError> {
        use Slot::*;
        if !self.has(Property::StrengthByDirection) {
            return Err(DataError::NotGiven.of(Property::StrengthByDirection));
        }
        let three = |slots: [Slot; 3]| {
            let mut out = [None; 3];
            for (to, slot) in out.iter_mut().zip(slots) {
                if self.slot(slot).is_some() {
                    *to = Some(self.positive_part(slot, t)?);
                }
            }
            Ok::<_, PropertyError>(out)
        };
        Ok(StrengthAlongAt {
            pull: three([TensileX, TensileY, TensileZ])?,
            push: three([CompressiveX, CompressiveY, CompressiveZ])?,
            shear: three([ShearStrengthYz, ShearStrengthXz, ShearStrengthXy])?,
        })
    }
}
