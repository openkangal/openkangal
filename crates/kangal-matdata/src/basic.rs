// SPDX-License-Identifier: AGPL-3.0-or-later
//! The few plain numbers a part and a linear study work with, taken from a
//! material at a temperature, and a material made of them
//! (docs/design/material-data.md, "Parts").

use crate::elastic::Elasticity;
use crate::expansion::{Expansion, ExpansionKind};
use crate::material::{Family, Material};
use crate::unit::Unit;
use crate::value::{Data, Directional, Quality, Value};
use crate::ROOM_TEMPERATURE;

/// The values a design material holds (kg/m³, MPa, 1/K). A zero is a value
/// nobody entered and counts as not given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BasicValues {
    pub density: f64,
    pub young: f64,
    pub poisson: f64,
    pub expansion: f64,
    pub yield_strength: f64,
}

/// The largest Poisson's ratio an isotropic stand-in takes: along some axes a
/// wood has a ratio that no isotropic material can have.
const LARGEST_POISSON: f64 = 0.45;
/// Temperatures closer than this (K) count as one.
const SAME_TEMPERATURE: f64 = 1e-3;

impl Material {
    /// The material of a part, whose table has zeros where nothing is known.
    /// Poisson's ratio is taken with Young's modulus, also when it is zero.
    pub fn from_basic(
        name: &str,
        family: Family,
        basic: BasicValues,
        quality: Quality,
        source: &str,
    ) -> Material {
        let raw = |v: f64, unit| Value::constant(v, unit).sourced(quality, source);
        let value = |v: f64, unit| (v != 0.0).then(|| raw(v, unit));
        Material {
            density: value(basic.density, Unit::KgPerM3),
            elasticity: value(basic.young, Unit::MPa).map(|young| Elasticity::Isotropic {
                young,
                poisson: raw(basic.poisson, Unit::One),
            }),
            expansion: value(basic.expansion, Unit::PerK).map(Expansion::from_room),
            yield_strength: value(basic.yield_strength, Unit::MPa),
            ..Material::new(name, family)
        }
    }

    /// The plain values at `t` kelvin; zero for what is not given there. Of a
    /// material with directions the values along its x axis stand for all.
    pub fn basic_at(&self, t: f64) -> BasicValues {
        let read = |v: &Option<Value>, unit| {
            let value = v.as_ref().map(|v| v.in_unit_at(t, unit));
            value.and_then(Result::ok).unwrap_or(0.0)
        };
        let (young, poisson) = self.elastic_pair_at(t).unwrap_or_default();
        BasicValues {
            density: match &self.density {
                Some(_) => read(&self.density, Unit::KgPerM3),
                None => self
                    .density_at(t)
                    .map_or(0.0, |d| d / Unit::KgPerM3.factor()),
            },
            young,
            poisson,
            expansion: self.expansion_from_room(t).unwrap_or(0.0),
            yield_strength: read(&self.yield_strength, Unit::MPa),
        }
    }

    /// Young's modulus (MPa) and Poisson's ratio an isotropic study works with.
    fn elastic_pair_at(&self, t: f64) -> Option<(f64, f64)> {
        // Refuses what is not possible, whatever the numbers look like.
        self.stiffness_at(t).ok()?;
        let (young, poisson) = match self.elasticity.as_ref()? {
            Elasticity::Isotropic { young, poisson } => (young, poisson),
            Elasticity::Orthotropic(o) => (&o.young[0], &o.poisson[2]),
        };
        let poisson_at = poisson.in_unit_at(t, Unit::One).ok()?;
        let poisson = match self.is_directional(crate::Property::Elasticity) {
            true => poisson_at.min(LARGEST_POISSON),
            false => poisson_at,
        };
        Some((young.in_unit_at(t, Unit::MPa).ok()?, poisson))
    }

    /// The mean coefficient (1/K) between room temperature and `t` along x.
    fn expansion_from_room(&self, t: f64) -> Option<f64> {
        let expansion = self.expansion.as_ref()?;
        let along = expansion.alpha.values().first()?;
        let span = t - ROOM_TEMPERATURE;
        let is_mean_from_room = match expansion.kind {
            ExpansionKind::Mean { from } => (from - ROOM_TEMPERATURE).abs() < SAME_TEMPERATURE,
            ExpansionKind::Tangent => false,
        };
        if matches!(along.data, Data::Constant(_))
            || is_mean_from_room
            || span.abs() < SAME_TEMPERATURE
        {
            return along.in_unit_at(t, Unit::PerK).ok();
        }
        Some(expansion.strain(t, ROOM_TEMPERATURE).ok()?[0] / span)
    }
}

impl Expansion {
    /// One mean coefficient from room temperature for every direction.
    pub fn from_room(alpha: Value) -> Expansion {
        Expansion {
            alpha: Directional::Same(alpha),
            kind: ExpansionKind::Mean {
                from: ROOM_TEMPERATURE,
            },
        }
    }
}
