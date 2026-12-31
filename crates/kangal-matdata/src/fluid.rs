// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases and liquids at a temperature and a pressure
//! (docs/design/material-data.md, "Fluids").

use crate::error::{DataError, PropertyError};
use crate::material::Material;
use crate::property::Property;
use crate::slot::Slot;
use crate::table::{check_temperature, Outside};
use crate::unit::{Dimension, Unit};
use crate::value::Data;

type Result<T> = std::result::Result<T, PropertyError>;

/// The pressure of the standard atmosphere, Pa.
pub const ATMOSPHERE: f64 = 101_325.0;

/// A fluid at one temperature and pressure. **SI units**, unlike the rest of
/// this crate: flow is calculated in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidState {
    /// kg/m³.
    pub density: f64,
    /// Dynamic viscosity, Pa·s.
    pub viscosity: f64,
    /// Growth of the volume, 1/K; `None` when nothing tells it.
    pub expansion: Option<f64>,
    /// W/(m·K).
    pub conductivity: Option<f64>,
    /// At constant pressure, J/(kg·K).
    pub heat_capacity: Option<f64>,
    /// J/(kg·K); only of a gas.
    pub gas_constant: Option<f64>,
}

impl FluidState {
    /// m²/s.
    pub fn kinematic_viscosity(&self) -> f64 {
        self.viscosity / self.density
    }

    pub fn prandtl(&self) -> Option<f64> {
        Some(self.viscosity * self.heat_capacity? / self.conductivity?)
    }

    /// Heat capacity at constant pressure over that at constant volume, of a
    /// gas.
    pub fn heat_ratio(&self) -> Option<f64> {
        let (cp, r) = (self.heat_capacity?, self.gas_constant?);
        (cp > r).then(|| cp / (cp - r))
    }
}

impl Material {
    /// J/(kg·K).
    pub fn gas_constant_at(&self, t: f64) -> Result<f64> {
        let p = Property::GasConstant;
        let v = self
            .gas_constant
            .as_ref()
            .ok_or(DataError::NotGiven.of(p))?;
        let v = v.positive_at(t, Dimension::HeatCapacity);
        Ok(v.map_err(|e| e.of(p))? / Unit::JPerKgK.factor())
    }

    /// The density of an ideal gas, kg/mm³, at a pressure in Pa.
    pub(crate) fn gas_density_at(&self, t: f64, pressure: f64) -> Result<f64> {
        check_temperature(t).map_err(|e| e.of(Property::Density))?;
        let density = pressure / (self.gas_constant_at(t)? * t);
        Ok(Unit::KgPerM3.to_interface(density))
    }

    /// Dynamic viscosity, N·s/mm²: the value or table given, else the law of
    /// Sutherland.
    pub fn viscosity_at(&self, t: f64) -> Result<f64> {
        let property = Property::Viscosity;
        if let Some(v) = &self.viscosity {
            let v = v.positive_at(t, Dimension::Viscosity);
            return v.map_err(|e| e.of(property));
        }
        let law = &self.sutherland;
        if law.is_empty() {
            return Err(DataError::NotGiven.of(property));
        }
        let read = |slot: Slot| {
            let v = self.slot(slot).ok_or(DataError::PartMissing(slot.label()));
            v.and_then(|v| v.positive_at(t, slot.dimension()))
                .map_err(|e| e.of(property))
        };
        let viscosity = read(Slot::SutherlandViscosity)?;
        let reference = read(Slot::SutherlandReference)?;
        let constant = read(Slot::SutherlandConstant)?;
        Ok(viscosity * (t / reference).powf(1.5) * (reference + constant) / (t + constant))
    }

    /// Growth of the volume, 1/K: of a gas 1/T, else from the slope of the
    /// density table, else three times the linear expansion.
    pub fn volume_expansion_at(&self, t: f64) -> Result<f64> {
        if self.has(Property::GasConstant) {
            check_temperature(t).map_err(|e| e.of(Property::Expansion))?;
            return Ok(1.0 / t);
        }
        if !self.points_of(Property::Density).is_empty() {
            return self.slope_of_density(t);
        }
        let expansion = self.expansion.as_ref();
        let expansion = expansion.ok_or(DataError::NotGiven.of(Property::Expansion))?;
        let sum = expansion.alpha.each(|v| v.at(t, Dimension::PerTemperature));
        Ok(sum.map_err(|e| e.of(Property::Expansion))?.iter().sum())
    }

    /// `-1 / density` times the slope of the density over a few kelvin around
    /// `t`, on one side at an end of the table.
    fn slope_of_density(&self, t: f64) -> Result<f64> {
        const STEP: f64 = 5.0;
        let here = self.density_at(t)?;
        let near = |t: f64| self.density_at(t).map_or((0.0, here), |d| (STEP, d));
        let ((below, cold), (above, hot)) = (near(t - STEP), near(t + STEP));
        match below + above > 0.0 {
            true => Ok((cold - hot) / (below + above) / here),
            false => Err(DataError::TooFewPoints.of(Property::Density)),
        }
    }

    /// The temperatures, K, all tables of a fluid know, those left out that may be carried on
    /// straight; `None`: no table ends anywhere.
    pub fn fluid_range(&self) -> Option<[f64; 2]> {
        let read = [
            Property::Viscosity,
            Property::HeatCapacity,
            Property::Conductivity,
            Property::Density,
        ];
        let values = read.into_iter().flat_map(|p| self.values(p));
        let ends = values.filter_map(|v| match &v.data {
            Data::Table(t) if t.outside != Outside::Extrapolate => {
                let known = t.kelvins();
                Some([*known.first()?, *known.last()?])
            }
            _ => None,
        });
        let both = |a: [f64; 2], b: [f64; 2]| [a[0].max(b[0]), a[1].min(b[1])];
        ends.reduce(both).filter(|[low, high]| low < high)
    }

    /// The fluid at `t` kelvin and `pressure` pascal. Density and viscosity
    /// have to be known; what else is not stays `None`.
    pub fn fluid_at(&self, t: f64, pressure: f64) -> Result<FluidState> {
        if !(pressure.is_finite() && pressure > 0.0) {
            return Err(DataError::BadArgument(pressure).of(Property::Density));
        }
        let density = match self.has(Property::GasConstant) {
            true => self.gas_density_at(t, pressure)?,
            false => self.density_at(t)?,
        };
        let known = |property, read: Result<f64>| match read {
            Err(e) if !self.has(property) => {
                debug_assert_eq!(e.error, DataError::NotGiven);
                Ok(None)
            }
            read => read.map(Some),
        };
        let conductivity = known(
            Property::Conductivity,
            self.conductivity_at(t).map(|k| k[0]),
        )?;
        let heat = known(Property::HeatCapacity, self.heat_capacity_at(t))?;
        Ok(FluidState {
            density: density / Unit::KgPerM3.factor(),
            viscosity: self.viscosity_at(t)? / Unit::PaS.factor(),
            expansion: self.volume_expansion_at(t).ok(),
            conductivity,
            heat_capacity: heat.map(|c| c / Unit::JPerKgK.factor()),
            gas_constant: known(Property::GasConstant, self.gas_constant_at(t))?,
        })
    }
}
