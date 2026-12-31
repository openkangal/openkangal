// SPDX-License-Identifier: AGPL-3.0-or-later
//! Between the material of a part and the full material data of
//! `kangal-matdata` (docs/design/materials.md, "One model").

use super::Material;
use kangal_matdata::{
    BasicValues, Data as Numbers, Elasticity, Expansion, Material as Data, Quality,
    TemperatureUnit, Unit, Value, ROOM_TEMPERATURE,
};
use serde::{Deserialize, Deserializer};

/// Reads the full data of a material; data of a shape this program does not
/// know is left out, and the plain numbers beside it still count.
pub(super) fn or_none<'d, D: Deserializer<'d>>(d: D) -> Result<Option<Box<Data>>, D::Error> {
    let raw = Option::<serde_json::Value>::deserialize(d)?;
    Ok(raw.and_then(|raw| match serde_json::from_value(raw) {
        Ok(data) => Some(Box::new(data)),
        Err(e) => {
            log::warn!("the full data of a material is not readable: {e}");
            None
        }
    }))
}

impl Material {
    /// A material of the library as a part keeps it.
    pub fn from_data(data: &Data) -> Material {
        let mut m = Material {
            name: data.name.clone(),
            family: data.family,
            density: 0.0,
            young_modulus: 0.0,
            poisson_ratio: 0.0,
            thermal_expansion: 0.0,
            yield_strength: 0.0,
            color: data.color,
            data: Some(Box::new(data.clone())),
        };
        m.set_basic(data.basic_at(ROOM_TEMPERATURE));
        m
    }

    /// Everything known of the material. One may have only its plain
    /// numbers.
    pub fn full_data(&self) -> Data {
        match &self.data {
            Some(data) => (**data).clone(),
            None => Data {
                color: self.color,
                ..Data::from_basic(&self.name, self.family, self.basic(), Quality::User, "")
            },
        }
    }

    /// The material with its plain numbers at `celsius`. What is not given at
    /// that temperature becomes zero, as everything that is not known.
    pub fn at(&self, celsius: f64) -> Material {
        let mut m = self.clone();
        if let Some(data) = &self.data {
            m.set_basic(data.basic_at(TemperatureUnit::Celsius.to_kelvin(celsius)));
        }
        m
    }

    /// The material with its density, at every temperature, `times` as high: that
    /// of a body in a simpler shape which keeps its mass.
    pub fn heavier(&self, times: f64) -> Material {
        let mut m = self.clone();
        m.density *= times;
        let own = m.data.as_mut().and_then(|d| d.density.as_mut());
        match own.map(|v| &mut v.data) {
            Some(Numbers::Constant(v)) => *v *= times,
            Some(Numbers::Table(t)) => t.values.iter_mut().for_each(|v| *v *= times),
            None => {}
        }
        m
    }

    /// The tensile strength at room temperature, MPa.
    pub fn tensile_strength(&self) -> Option<f64> {
        let data = self.data.as_ref()?;
        data.tensile_strength_at(ROOM_TEMPERATURE).ok()
    }

    /// The least inside radius of a bend over the thickness of a sheet.
    pub fn least_bend(&self) -> Option<f64> {
        let data = self.data.as_ref()?;
        data.least_bend_at(ROOM_TEMPERATURE).ok()
    }

    /// The true plastic strain at which it breaks.
    pub fn breaking_strain(&self) -> Option<f64> {
        let data = self.data.as_ref()?;
        data.breaking_strain_at(ROOM_TEMPERATURE).ok()
    }

    /// Is it the same material? One that has only the plain
    /// numbers is compared by them.
    pub fn is_same_as(&self, other: &Material) -> bool {
        let plain = |m: &Material| (m.basic(), m.family, m.color);
        self.name == other.name
            && match (&self.data, &other.data) {
                (Some(a), Some(b)) => a == b,
                _ => plain(self) == plain(other),
            }
    }

    fn basic(&self) -> BasicValues {
        BasicValues {
            density: self.density,
            young: self.young_modulus,
            poisson: self.poisson_ratio,
            expansion: self.thermal_expansion,
            yield_strength: self.yield_strength,
        }
    }

    fn set_basic(&mut self, basic: BasicValues) {
        self.density = basic.density;
        self.young_modulus = basic.young;
        self.poisson_ratio = basic.poisson;
        self.thermal_expansion = basic.expansion;
        self.yield_strength = basic.yield_strength;
    }

    /// The full data after the name or plain numbers were typed over: a
    /// number that changed replaces its value, as entered by the user; the
    /// others keep their tables and sources.
    pub fn edited_data(&self) -> Data {
        let mut data = self.full_data();
        data.name = self.name.trim().to_owned();
        data.family = self.family;
        data.color = self.color;
        let (old, new) = (data.basic_at(ROOM_TEMPERATURE), self.basic());
        let typed = |v: f64, unit| (v != 0.0).then(|| Value::constant(v, unit));
        if new.density != old.density {
            data.density = typed(new.density, Unit::KgPerM3);
        }
        if (new.young, new.poisson) != (old.young, old.poisson) {
            data.elasticity = typed(new.young, Unit::MPa).map(|young| Elasticity::Isotropic {
                young,
                poisson: Value::constant(new.poisson, Unit::One),
            });
        }
        if new.expansion != old.expansion {
            data.expansion = typed(new.expansion, Unit::PerK).map(Expansion::from_room);
        }
        if new.yield_strength != old.yield_strength {
            data.yield_strength = typed(new.yield_strength, Unit::MPa);
        }
        data
    }
}
