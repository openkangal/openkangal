// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of a material at a temperature, in interface units. Every
//! function refuses what is not given or not possible and names the property
//! (docs/design/material-data.md).

use crate::curve::{Hardening, Life};
use crate::elastic::Matrix6;
use crate::error::{DataError, PropertyError};
use crate::fluid::ATMOSPHERE;
use crate::lists::check_names;
use crate::material::Material;
use crate::property::Property;
use crate::unit::Dimension;
use crate::value::Value;

type Result<T> = std::result::Result<T, PropertyError>;

/// Tonnes in a kilogram: the tonne is the mass that goes with mm, N, s.
const TONNE_PER_KG: f64 = 1e-3;

pub(crate) fn given<T>(value: &Option<T>, property: Property) -> Result<&T> {
    value.as_ref().ok_or(DataError::NotGiven.of(property))
}

impl Material {
    fn positive(
        &self,
        value: &Option<Value>,
        property: Property,
        dimension: Dimension,
        t: f64,
    ) -> Result<f64> {
        given(value, property)?
            .positive_at(t, dimension)
            .map_err(|e| e.of(property))
    }

    /// kg/mm³: masses and heat. Of a gas without a density of its own the
    /// one under the pressure of the atmosphere.
    pub fn density_at(&self, t: f64) -> Result<f64> {
        if self.density.is_none() && self.has(Property::GasConstant) {
            return self.gas_density_at(t, ATMOSPHERE);
        }
        self.positive(&self.density, Property::Density, Dimension::Density, t)
    }

    /// tonne/mm³: the density that goes with stiffness in N/mm and time in s,
    /// because 1 N = 1 tonne·mm/s².
    pub fn mass_density_at(&self, t: f64) -> Result<f64> {
        Ok(self.density_at(t)? * TONNE_PER_KG)
    }

    /// The 6x6 stiffness (MPa) along the material axes.
    pub fn stiffness_at(&self, t: f64) -> Result<Matrix6> {
        given(&self.elasticity, Property::Elasticity)?
            .stiffness_at(t)
            .map_err(|e| e.of(Property::Elasticity))
    }

    /// Young's modulus (MPa) and Poisson's ratio of an isotropic material.
    pub fn isotropic_at(&self, t: f64) -> Result<(f64, f64)> {
        given(&self.elasticity, Property::Elasticity)?
            .isotropic_at(t)
            .map_err(|e| e.of(Property::Elasticity))
    }

    /// The free thermal strain along the material axes at `t`, of a body
    /// without strain at `free`.
    pub fn thermal_strain_at(&self, t: f64, free: f64) -> Result<[f64; 3]> {
        given(&self.expansion, Property::Expansion)?
            .strain(t, free)
            .map_err(|e| e.of(Property::Expansion))
    }

    /// MPa.
    pub fn yield_strength_at(&self, t: f64) -> Result<f64> {
        let p = Property::YieldStrength;
        self.positive(&self.yield_strength, p, Dimension::Stress, t)
    }

    /// MPa.
    pub fn tensile_strength_at(&self, t: f64) -> Result<f64> {
        let p = Property::TensileStrength;
        self.positive(&self.tensile_strength, p, Dimension::Stress, t)
    }

    /// MPa.
    pub fn compressive_strength_at(&self, t: f64) -> Result<f64> {
        let p = Property::CompressiveStrength;
        self.positive(&self.compressive_strength, p, Dimension::Stress, t)
    }

    /// mW/(mm·K) along the material axes.
    pub fn conductivity_at(&self, t: f64) -> Result<[f64; 3]> {
        given(&self.conductivity, Property::Conductivity)?
            .each(|v| v.positive_at(t, Dimension::Conductivity))
            .map_err(|e| e.of(Property::Conductivity))
    }

    /// N·mm/(kg·K).
    pub fn heat_capacity_at(&self, t: f64) -> Result<f64> {
        let p = Property::HeatCapacity;
        self.positive(&self.heat_capacity, p, Dimension::HeatCapacity, t)
    }

    /// Density times heat capacity, N·mm/(mm³·K).
    pub fn volumetric_heat_capacity_at(&self, t: f64) -> Result<f64> {
        Ok(self.density_at(t)? * self.heat_capacity_at(t)?)
    }

    /// The life under a stress amplitude (MPa) at the curve's stress ratio.
    pub fn life_at(&self, t: f64, amplitude: f64) -> Result<Life> {
        given(&self.sn_curve, Property::SnCurve)?
            .life_at(t, amplitude)
            .map_err(|e| e.of(Property::SnCurve))
    }

    /// True yield stress over plastic strain. Needs Young's modulus too.
    pub fn hardening_at(&self, t: f64) -> Result<Hardening> {
        let curve = given(&self.stress_strain, Property::StressStrain)?;
        let elasticity = given(&self.elasticity, Property::Elasticity)?;
        curve
            .hardening_at(t, |t| Ok(elasticity.isotropic_at(t)?.0))
            .map_err(|e| e.of(Property::StressStrain))
    }

    /// The damping ratio of a mode with the angular frequency `omega`, rad/s.
    pub fn damping_ratio_at(&self, t: f64, omega: f64) -> Result<f64> {
        given(&self.damping, Property::Damping)?
            .ratio_at(t, omega)
            .map_err(|e| e.of(Property::Damping))
    }

    /// Can `property` be used at `t` kelvin?
    pub fn try_at(&self, property: Property, t: f64) -> Result<()> {
        match property {
            Property::Density => self.density_at(t).map(drop),
            Property::Elasticity => self.stiffness_at(t).map(drop),
            Property::Expansion => self.thermal_strain_at(t, t).map(drop),
            Property::YieldStrength => self.yield_strength_at(t).map(drop),
            Property::TensileStrength => self.tensile_strength_at(t).map(drop),
            Property::CompressiveStrength => self.compressive_strength_at(t).map(drop),
            Property::StrengthByDirection => self.strength_along_at(t).map(drop),
            Property::Conductivity => self.conductivity_at(t).map(drop),
            Property::HeatCapacity => self.heat_capacity_at(t).map(drop),
            Property::SnCurve => self.try_sn_curves(t).map_err(|e| e.of(property)),
            Property::StressStrain => self.hardening_at(t).map(drop),
            Property::Damping => self.damping_ratio_at(t, 1.0).map(drop),
            Property::BreakingStrain => self.breaking_strain_at(t).map(drop),
            Property::KinematicShare => self.kinematic_share_at(t).map(drop),
            Property::FastFlow => self.fast_flow_at(t).map(drop),
            Property::Rubber => self.rubber_at(t).map(drop),
            Property::Relaxation => self.relaxation_at(t).map(drop),
            Property::SpecialLaw => self.special_law_at(t).map(drop),
            Property::BreakingByState => self.breaking_by_state_at(t).map(drop),
            Property::MeanSensitivity => self.mean_sensitivity_at(t).map(drop),
            Property::StrainLife => self.strain_life_at(t).map(drop),
            Property::CyclicCurve => self.cyclic_curve_at(t).map(drop),
            Property::CreepRupture => {
                let creep = self.creep_rupture.try_at(t);
                creep.map_err(|e| e.of(property))
            }
            Property::CreepRate => self.creep_rate_at(t).map(drop),
            Property::Emissivity => self.emissivity_at(t).map(drop),
            Property::MeltingTemperature => self.melting_range().map(drop),
            Property::LatentHeat => self.latent_heat().map(drop),
            Property::Resistivity => self.resistivity_at(t).map(drop),
            Property::Permittivity => self.permittivity_at(t).map(drop),
            Property::LossTangent => self.loss_tangent_at(t).map(drop),
            Property::DielectricStrength => self.dielectric_strength_at(t).map(drop),
            Property::Permeability => self.permeability_at(t).map(drop),
            Property::Magnetization => self.magnetization_at(t).map(drop),
            Property::Remanence => self.remanence_at(t).map(drop),
            Property::Coercivity => self.coercivity_at(t).map(drop),
            Property::ServiceTemperature => self.service_temperature().map(drop),
            Property::GasConstant => self.gas_constant_at(t).map(drop),
            Property::Viscosity => self.viscosity_at(t).map(drop),
            Property::MeltFlow => self.melt_flow_at(t).map(drop),
            Property::MeltVolume => self.melt_volume_at(t).map(drop),
            Property::FractureToughness => self.fracture_toughness_at(t).map(drop),
            Property::CrackGrowth => self.crack_growth_at(t).map(drop),
            Property::Hardness => self.check_hardness(t),
            Property::Friction => self.try_friction().map_err(|e| e.of(property)),
            Property::Machinability => self
                .positive(&self.machinability, property, Dimension::Ratio, t)
                .map(drop),
            Property::LeastBend => self.least_bend_at(t).map(drop),
            Property::Processes => self.try_processes().map_err(|e| e.of(property)),
        }
    }

    /// The main curve at `t`; those at other stress ratios are only checked:
    /// where they do not reach, the main curve still tells a life.
    fn try_sn_curves(&self, t: f64) -> std::result::Result<(), DataError> {
        let main = self.sn_curve.as_ref().ok_or(DataError::NotGiven)?;
        main.amplitudes_at(t)?;
        if self.sn_other_ratios.is_empty() {
            return Ok(());
        }
        self.sn_other_ratios.iter().try_for_each(|c| c.check())?;
        let all = std::iter::once(main).chain(&self.sn_other_ratios);
        let ratios: Option<Vec<f64>> = all.map(|c| c.stress_ratio).collect();
        let mut ratios = ratios.ok_or(DataError::StressRatios)?;
        ratios.sort_by(f64::total_cmp);
        match ratios.windows(2).any(|w| w[1] - w[0] < 1e-9) {
            true => Err(DataError::StressRatios),
            false => Ok(()),
        }
    }

    fn try_friction(&self) -> std::result::Result<(), DataError> {
        if self.friction.is_empty() {
            return Err(DataError::NotGiven);
        }
        self.friction.iter().try_for_each(|p| p.check())?;
        let name = |p: &crate::FrictionPair| match p.state.trim() {
            "" => p.partner.trim().to_owned(),
            state => format!("{}, {state}", p.partner.trim()),
        };
        check_names(self.friction.iter().map(name))
    }

    fn try_processes(&self) -> std::result::Result<(), DataError> {
        if self.processes.is_empty() {
            return Err(DataError::NotGiven);
        }
        self.processes.iter().try_for_each(|p| p.check())?;
        check_names(self.processes.iter().map(|p| p.process.label().to_owned()))
    }

    /// The temperatures (K) at which `property` has a point, rising.
    pub fn points_of(&self, property: Property) -> Vec<f64> {
        let curves = match property {
            Property::SnCurve => self.sn_curve.as_ref().map(|c| &c.curves),
            Property::StressStrain => self.stress_strain.as_ref().map(|c| &c.curves),
            Property::Magnetization => self.magnetization.as_ref().map(|c| &c.curves),
            _ => None,
        };
        let mut k: Vec<f64> = self
            .values(property)
            .into_iter()
            .flat_map(Value::kelvins)
            .chain(curves.into_iter().flatten().filter_map(|c| c.temperature))
            .collect();
        match property {
            Property::CreepRupture => k = self.creep_rupture.kelvins(),
            Property::SpecialLaw => k = self.special_law.iter().flat_map(|l| l.kelvins()).collect(),
            Property::BreakingByState => {
                k = (self.breaking_by_state.iter())
                    .flat_map(|l| l.kelvins())
                    .collect();
            }
            _ => {}
        }
        k.sort_by(f64::total_cmp);
        k.dedup();
        k
    }
}
