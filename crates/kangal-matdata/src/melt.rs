// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a plastic does while it is moulded, as plain numbers: how its melt
//! flows and how much room it takes (docs/design/moulding.md, "The melt").

use crate::error::{DataError, PropertyError};
use crate::material::Material;
use crate::property::Property;
use crate::slot::Slot;
use crate::unit::Dimension;

type Result<T> = std::result::Result<T, PropertyError>;

/// The law of Cross with the temperature after Williams, Landel and Ferry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeltFlowAt {
    /// 0 to 1.
    pub exponent: f64,
    /// MPa.
    pub limit: f64,
    /// MPa·s.
    pub viscosity: f64,
    /// K.
    pub reference: f64,
    /// K/MPa.
    pub by_pressure: f64,
    pub fall: f64,
    /// K.
    pub span: f64,
    /// K.
    pub freezes: f64,
    /// W/(m·K).
    pub conductivity: f64,
    /// MPa/K.
    pub capacity: f64,
}

/// The equation of Tait; volumes in cm³/g, pressures in MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeltVolumeAt {
    /// `b1` to `b4` of the melt.
    pub melt: [f64; 4],
    pub solid: [f64; 4],
    /// `b5`, `b6`.
    pub turns: [f64; 2],
    /// `b7` to `b9`.
    pub crystals: [f64; 3],
}

/// mm³/kg in one cm³/g.
const CM3_PER_G: f64 = 1e6;

impl Material {
    /// `t` counts for what is taken from the material itself.
    pub fn melt_flow_at(&self, t: f64) -> Result<MeltFlowAt> {
        let of = |slot| self.positive_part(slot, t);
        let zero = |slot| match self.slot(slot) {
            Some(_) => self.melt_number(slot, t),
            None => Ok(0.0),
        };
        let exponent = self.melt_number(Slot::MeltExponent, t)?;
        if !(0.0..=1.0).contains(&exponent) {
            return Err(DataError::AboveOne(exponent).of(Property::MeltFlow));
        }
        let own = MeltFlowAt {
            exponent,
            limit: of(Slot::MeltLimit)?,
            viscosity: of(Slot::MeltViscosity)?,
            reference: of(Slot::MeltReference)?,
            by_pressure: zero(Slot::MeltByPressure)?,
            fall: of(Slot::MeltFall)?,
            span: of(Slot::MeltSpan)?,
            freezes: of(Slot::MeltFreezes)?,
            conductivity: match self.slot(Slot::MeltConductivity) {
                Some(_) => of(Slot::MeltConductivity)?,
                None => self.conductivity_at(t)?[0],
            },
            capacity: match self.slot(Slot::MeltCapacity) {
                Some(_) => of(Slot::MeltCapacity)?,
                None => self.density_at(t)? * self.heat_capacity_at(t)?,
            },
        };
        Ok(own)
    }

    pub fn melt_volume_at(&self, t: f64) -> Result<MeltVolumeAt> {
        let of = |slot| self.positive_part(slot, t);
        let volume = |slot| of(slot).map(|v| v / CM3_PER_G);
        // Only crystals have the last three.
        let more = |slot: Slot| match self.slot(slot) {
            Some(_) => self.melt_number(slot, t),
            None => Ok(0.0),
        };
        Ok(MeltVolumeAt {
            melt: [
                volume(Slot::TaitMelt1)?,
                volume(Slot::TaitMelt2)?,
                of(Slot::TaitMelt3)?,
                of(Slot::TaitMelt4)?,
            ],
            solid: [
                volume(Slot::TaitSolid1)?,
                volume(Slot::TaitSolid2)?,
                of(Slot::TaitSolid3)?,
                of(Slot::TaitSolid4)?,
            ],
            turns: [of(Slot::Tait5)?, more(Slot::Tait6)?],
            crystals: [
                more(Slot::Tait7)? / CM3_PER_G,
                more(Slot::Tait8)?,
                more(Slot::Tait9)?,
            ],
        })
    }

    fn melt_number(&self, slot: Slot, t: f64) -> Result<f64> {
        let dimension: Dimension = slot.dimension();
        self.part(slot)
            .and_then(|v| v.at(t, dimension))
            .map_err(|e| e.of(slot.property()))
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn the_melts_of_the_library_can_be_used() {
        let melts = |m: &&Material| m.has(Property::MeltFlow);
        let names: Vec<&str> = (builtin::materials().iter().filter(melts))
            .map(|m| m.name.as_str())
            .collect();
        assert!(names.len() >= 4, "{names:?}");
        for m in builtin::materials().iter().filter(melts) {
            let f = m.melt_flow_at(500.0).unwrap();
            assert!((0.1..0.5).contains(&f.conductivity), "{}: {f:?}", m.name);
            assert!((1.5..3.0).contains(&f.capacity), "{}: {f:?}", m.name);
            assert!((0.01..2.0).contains(&f.limit), "{}: {f:?}", m.name);
        }
        let v = builtin::find("PC").unwrap().melt_volume_at(300.0).unwrap();
        assert!((v.melt[0] - 0.859).abs() < 1e-9 && (v.turns[0] - 417.06).abs() < 1e-9);
    }

    #[test]
    fn what_is_missing_is_named() {
        let mut m = builtin::find("PP").unwrap();
        m.set_slot(Slot::MeltFall, None).unwrap();
        let e = m.melt_flow_at(500.0).unwrap_err();
        assert!(e.to_string().contains("A1"), "{e}");
        let bare = Material::new("x", Family::Plastic);
        let e = bare.melt_flow_at(500.0).unwrap_err();
        assert_eq!(e.error, error::DataError::NotGiven);
    }
}
