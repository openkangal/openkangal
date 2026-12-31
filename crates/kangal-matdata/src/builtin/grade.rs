// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writes a built-in material down value by value, each with the source named
//! before it (docs/design/material-data.md, "Built-in library").

use super::{EXPECTED, SMALLEST, TYPICAL};
use crate::expansion::Expansion;
use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::table::{Outside, Table};
use crate::unit::{TemperatureUnit, Unit};
use crate::value::{Directional, Quality, Value};

/// A number, or points over degrees Celsius.
pub(super) enum Reading {
    One(f64),
    Table(Vec<(f64, f64)>),
}

impl From<f64> for Reading {
    fn from(v: f64) -> Reading {
        Reading::One(v)
    }
}

impl From<&[(f64, f64)]> for Reading {
    fn from(points: &[(f64, f64)]) -> Reading {
        Reading::Table(points.to_vec())
    }
}

impl<const N: usize> From<[(f64, f64); N]> for Reading {
    fn from(points: [(f64, f64); N]) -> Reading {
        Reading::Table(points.to_vec())
    }
}

/// A material being written down.
pub(super) struct Grade {
    material: Material,
    quality: Quality,
    source: String,
    last: Option<Slot>,
}

/// A grade of `family` in `group`; the values that follow are to be checked
/// until a source is named.
pub(super) fn grade(family: Family, group: &str, name: &str, color: [u8; 3]) -> Grade {
    let material = Material {
        group: group.into(),
        color,
        ..Material::new(name, family)
    };
    Grade {
        material,
        quality: Quality::Typical,
        source: TYPICAL.into(),
        last: None,
    }
}

impl Grade {
    pub fn about(mut self, description: &str) -> Grade {
        self.material.description = description.into();
        self
    }

    /// The same grade in other standards; the search finds it by them.
    pub fn also(mut self, names: &str) -> Grade {
        let text = &mut self.material.description;
        *text = format!("{}. Also {names}", text.trim_end_matches('.'));
        self
    }

    /// The values that follow come from `source`.
    pub fn from(mut self, source: &str) -> Grade {
        (self.quality, self.source) = (Quality::Typical, source.into());
        self
    }

    /// The standard named states the values that follow, and they were compared
    /// with its text.
    pub fn stated(mut self, standard: &str) -> Grade {
        (self.quality, self.source) = (Quality::Standard, standard.into());
        self
    }

    /// For the values that follow no source was found.
    pub fn unchecked(self) -> Grade {
        self.from(TYPICAL)
    }

    /// The values that follow are derived: `rule` says how.
    pub fn estimated(mut self, rule: &str) -> Grade {
        (self.quality, self.source) = (Quality::Estimated, rule.into());
        self
    }

    /// Orders of magnitude follow.
    pub fn example(mut self) -> Grade {
        (self.quality, self.source) = (Quality::Example, super::EXAMPLE.into());
        self
    }

    /// As [`Grade::from`], unless `source` is empty.
    pub fn with_source(self, source: &str) -> Grade {
        match source {
            "" => self,
            _ => self.from(source),
        }
    }

    /// Remembers something about the value just given.
    pub fn note(mut self, note: &str) -> Grade {
        let last = self.last.expect("a value before its note");
        let value = self.material.slot(last).cloned().expect("just given");
        self.write(last, value.note(note));
        self
    }

    fn write(&mut self, slot: Slot, value: Value) {
        self.material
            .set_slot(slot, Some(value))
            .expect("the unit and order fit");
    }

    fn value(&self, reading: Reading, unit: Unit) -> Value {
        // Outside the points of a data sheet the nearest one holds, as the
        // one number of a sheet without a table does.
        let table = |p: Vec<_>| Table::new(TemperatureUnit::Celsius, &p).outside(Outside::Hold);
        let value = match reading {
            Reading::One(v) => Value::constant(v, unit),
            Reading::Table(points) => Value::table(table(points), unit),
        };
        value.sourced(self.quality, &self.source)
    }

    /// A value in the usual unit of its slot.
    pub fn put(mut self, slot: Slot, reading: impl Into<Reading>) -> Grade {
        let value = self.value(reading.into(), slot.usual_unit());
        self.write(slot, value);
        self.last = Some(slot);
        self
    }

    /// kg/m³.
    pub fn density(self, v: f64) -> Grade {
        self.put(Slot::Density, v)
    }

    /// Young's modulus, MPa; Poisson's ratio after it.
    pub fn young(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::Young, v)
    }

    pub fn poisson(self, v: f64) -> Grade {
        self.put(Slot::Poisson, v)
    }

    /// Poisson's ratio where the source of the modulus gives none.
    pub fn usual_poisson(mut self, v: f64) -> Grade {
        let value = Value::constant(v, Unit::One).sourced(Quality::Typical, TYPICAL);
        self.write(Slot::Poisson, value);
        self
    }

    /// The mean coefficient from 20 °C up to a temperature, 1e-6/K.
    pub fn expansion(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::Expansion, v)
    }

    /// W/(m·K).
    pub fn conductivity(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::Conductivity, v)
    }

    /// J/(kg·K).
    pub fn heat_capacity(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::HeatCapacity, v)
    }

    /// Yield and tensile strength (MPa) that a standard or the maker
    /// guarantees, for the size or state `held_by`.
    pub fn least(self, yields: f64, tensile: f64, held_by: &str) -> Grade {
        self.both(yields, tensile, SMALLEST, held_by)
    }

    /// Yield and tensile strength (MPa) one may expect, not guaranteed.
    pub fn usual(self, yields: f64, tensile: f64, held_by: &str) -> Grade {
        self.both(yields, tensile, EXPECTED, held_by)
    }

    fn both(self, yields: f64, tensile: f64, what: &str, held_by: &str) -> Grade {
        let note = match held_by {
            "" => what.to_owned(),
            _ => format!("{what}: {held_by}"),
        };
        (self.yields(yields).note(&note))
            .tensile(tensile)
            .note(&note)
    }

    /// Yield strength or 0.2 % proof stress, MPa.
    pub fn yields(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::Yield, v)
    }

    /// MPa.
    pub fn tensile(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::Tensile, v)
    }

    /// MPa.
    pub fn compressive(self, v: impl Into<Reading>) -> Grade {
        self.put(Slot::Compressive, v)
    }

    /// Strength (MPa) and ductility coefficients, each with its exponent.
    pub fn strain_life(self, strength: [f64; 2], ductility: [f64; 2]) -> Grade {
        self.put(Slot::FatigueStrength, strength[0])
            .put(Slot::FatigueStrengthExponent, strength[1])
            .put(Slot::FatigueDuctility, ductility[0])
            .put(Slot::FatigueDuctilityExponent, ductility[1])
    }

    /// Strength (MPa) and exponent of the settled cycle.
    pub fn cyclic(self, strength: f64, exponent: f64) -> Grade {
        self.put(Slot::CyclicStrength, strength)
            .put(Slot::CyclicExponent, exponent)
    }

    /// Along the material axes, by axis: Young's moduli; Poisson's ratios yz,
    /// xz, xy; shear moduli yz, xz, xy.
    pub fn orthotropic(self, young: [f64; 3], poisson: [f64; 3], shear: [f64; 3]) -> Grade {
        use Slot::*;
        let all = [
            ([YoungX, YoungY, YoungZ], young),
            ([PoissonYz, PoissonXz, PoissonXy], poisson),
            ([ShearYz, ShearXz, ShearXy], shear),
        ];
        let all = all
            .into_iter()
            .flat_map(|(slots, v)| slots.into_iter().zip(v));
        all.fold(self, |g, (slot, v)| g.put(slot, v))
    }

    /// Mean coefficients along the axes, 1e-6/K.
    pub fn expansion_axes(mut self, v: [f64; 3]) -> Grade {
        let axes = v.map(|v| self.value(v.into(), Unit::MicroPerK));
        let mut expansion = Expansion::from_room(axes[0].clone());
        expansion.alpha = Directional::Axes(Box::new(axes));
        self.material.expansion = Some(expansion);
        self
    }

    /// W/(m·K).
    pub fn conductivity_axes(mut self, v: [f64; 3]) -> Grade {
        let axes = v.map(|v| self.value(v.into(), Unit::WPerMK));
        self.material.conductivity = Some(Directional::Axes(Box::new(axes)));
        self
    }

    /// Whatever has no word of its own here.
    pub fn with(mut self, change: impl FnOnce(&mut Material)) -> Grade {
        change(&mut self.material);
        self
    }

    pub fn done(self) -> Material {
        self.material
    }
}
