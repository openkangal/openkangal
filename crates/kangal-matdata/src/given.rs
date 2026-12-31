// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a material is given, property by property: its values, marks, and
//! how a property is taken away or over (docs/design/material-data.md).

use crate::damping::Damping;
use crate::elastic::Elasticity;
use crate::lists::ProcessFit;
use crate::material::Material;
use crate::property::Property;
use crate::value::{is_to_check, Quality, Value};

/// Quality, source and note of one entry, to change.
pub struct Mark<'a> {
    pub quality: &'a mut Quality,
    pub source: &'a mut String,
    pub note: &'a mut String,
}

/// The [`Mark`] of a value, a curve or an entry of a list.
macro_rules! mark {
    ($entry:expr) => {{
        let entry = $entry;
        Mark {
            quality: &mut entry.quality,
            source: &mut entry.source,
            note: &mut entry.note,
        }
    }};
}

impl Material {
    /// The values of a property whose values are given one by one, in the
    /// order of their slots; empty for one of another shape.
    pub(crate) fn parts(&self, property: Property) -> Vec<&Option<Value>> {
        match property {
            Property::Density => vec![&self.density],
            Property::YieldStrength => vec![&self.yield_strength],
            Property::TensileStrength => vec![&self.tensile_strength],
            Property::CompressiveStrength => vec![&self.compressive_strength],
            Property::StrengthByDirection => self.strength_along.parts(),
            Property::HeatCapacity => vec![&self.heat_capacity],
            Property::BreakingStrain => vec![&self.breaking_strain],
            Property::KinematicShare => vec![&self.kinematic_share],
            Property::FastFlow => self.fast_flow.parts(),
            Property::Rubber => self.rubber.parts(),
            Property::Relaxation => self.relaxation.parts(),
            Property::MeanSensitivity => vec![&self.mean_sensitivity],
            Property::StrainLife => self.strain_life.parts(),
            Property::CyclicCurve => self.cyclic_curve.parts(),
            Property::CreepRate => self.creep_rate.parts(),
            Property::Emissivity => vec![&self.emissivity],
            Property::MeltingTemperature => vec![&self.melting_temperature, &self.melting_end],
            Property::LatentHeat => vec![&self.latent_heat],
            Property::Resistivity => vec![&self.resistivity],
            Property::Permittivity => vec![&self.permittivity],
            Property::LossTangent => vec![&self.loss_tangent],
            Property::DielectricStrength => vec![&self.dielectric_strength],
            Property::Permeability => vec![&self.permeability],
            Property::Remanence => vec![&self.remanence],
            Property::Coercivity => vec![&self.coercivity],
            Property::ServiceTemperature => vec![&self.service_temperature],
            Property::GasConstant => vec![&self.gas_constant],
            Property::Viscosity => {
                let mut all = vec![&self.viscosity];
                all.extend(self.sutherland.parts());
                all
            }
            Property::MeltFlow => self.melt_flow.parts(),
            Property::MeltVolume => self.melt_volume.parts(),
            Property::FractureToughness => vec![&self.fracture_toughness],
            Property::CrackGrowth => self.crack_growth.parts(),
            Property::Hardness => self.hardness.parts(),
            Property::Machinability => vec![&self.machinability],
            Property::LeastBend => vec![&self.least_bend],
            Property::Elasticity
            | Property::Expansion
            | Property::Conductivity
            | Property::Damping
            | Property::SnCurve
            | Property::StressStrain
            | Property::Magnetization
            | Property::CreepRupture
            | Property::SpecialLaw
            | Property::BreakingByState
            | Property::Friction
            | Property::Processes => vec![],
        }
    }

    /// The same to change. The order is that of [`Material::parts`].
    pub(crate) fn parts_mut(&mut self, property: Property) -> Vec<&mut Option<Value>> {
        match property {
            Property::Density => vec![&mut self.density],
            Property::YieldStrength => vec![&mut self.yield_strength],
            Property::TensileStrength => vec![&mut self.tensile_strength],
            Property::CompressiveStrength => vec![&mut self.compressive_strength],
            Property::StrengthByDirection => self.strength_along.parts_mut(),
            Property::HeatCapacity => vec![&mut self.heat_capacity],
            Property::BreakingStrain => vec![&mut self.breaking_strain],
            Property::KinematicShare => vec![&mut self.kinematic_share],
            Property::FastFlow => self.fast_flow.parts_mut(),
            Property::Rubber => self.rubber.parts_mut(),
            Property::Relaxation => self.relaxation.parts_mut(),
            Property::MeanSensitivity => vec![&mut self.mean_sensitivity],
            Property::StrainLife => self.strain_life.parts_mut(),
            Property::CyclicCurve => self.cyclic_curve.parts_mut(),
            Property::CreepRate => self.creep_rate.parts_mut(),
            Property::Emissivity => vec![&mut self.emissivity],
            Property::MeltingTemperature => {
                vec![&mut self.melting_temperature, &mut self.melting_end]
            }
            Property::LatentHeat => vec![&mut self.latent_heat],
            Property::Resistivity => vec![&mut self.resistivity],
            Property::Permittivity => vec![&mut self.permittivity],
            Property::LossTangent => vec![&mut self.loss_tangent],
            Property::DielectricStrength => vec![&mut self.dielectric_strength],
            Property::Permeability => vec![&mut self.permeability],
            Property::Remanence => vec![&mut self.remanence],
            Property::Coercivity => vec![&mut self.coercivity],
            Property::ServiceTemperature => vec![&mut self.service_temperature],
            Property::GasConstant => vec![&mut self.gas_constant],
            Property::Viscosity => {
                let mut all = vec![&mut self.viscosity];
                all.extend(self.sutherland.parts_mut());
                all
            }
            Property::MeltFlow => self.melt_flow.parts_mut(),
            Property::MeltVolume => self.melt_volume.parts_mut(),
            Property::FractureToughness => vec![&mut self.fracture_toughness],
            Property::CrackGrowth => self.crack_growth.parts_mut(),
            Property::Hardness => self.hardness.parts_mut(),
            Property::Machinability => vec![&mut self.machinability],
            Property::LeastBend => vec![&mut self.least_bend],
            Property::Elasticity
            | Property::Expansion
            | Property::Conductivity
            | Property::Damping
            | Property::SnCurve
            | Property::StressStrain
            | Property::Magnetization
            | Property::CreepRupture
            | Property::SpecialLaw
            | Property::BreakingByState
            | Property::Friction
            | Property::Processes => vec![],
        }
    }

    pub fn has(&self, property: Property) -> bool {
        match property {
            Property::Elasticity => self.elasticity.is_some(),
            Property::Expansion => self.expansion.is_some(),
            Property::Conductivity => self.conductivity.is_some(),
            Property::Damping => self.damping.is_some(),
            Property::SnCurve => self.sn_curve.is_some() || !self.sn_other_ratios.is_empty(),
            Property::StressStrain => self.stress_strain.is_some(),
            Property::Magnetization => self.magnetization.is_some(),
            Property::CreepRupture => !self.creep_rupture.is_empty(),
            Property::SpecialLaw => self.special_law.is_some(),
            Property::BreakingByState => self.breaking_by_state.is_some(),
            Property::Friction => !self.friction.is_empty(),
            Property::Processes => !self.processes.is_empty(),
            _ => self.parts(property).iter().any(|v| v.is_some()),
        }
    }

    /// The single values behind `property` (none for a curve or when the
    /// property is not given).
    pub fn values(&self, property: Property) -> Vec<&Value> {
        match property {
            Property::Elasticity => self.elasticity.as_ref().map_or(vec![], Elasticity::values),
            Property::Expansion => match &self.expansion {
                Some(e) => e.alpha.values().iter().collect(),
                None => vec![],
            },
            Property::Conductivity => match &self.conductivity {
                Some(c) => c.values().iter().collect(),
                None => vec![],
            },
            Property::Damping => self.damping.as_ref().map_or(vec![], Damping::values),
            Property::Friction => (self.friction.iter())
                .flat_map(|p| p.sticking.iter().chain(&p.sliding))
                .collect(),
            Property::Processes => (self.processes.iter())
                .flat_map(|p| &p.smallest_wall)
                .collect(),
            _ => self.parts(property).into_iter().flatten().collect(),
        }
    }

    /// Every single value under `property`, to change.
    pub(crate) fn values_mut(&mut self, property: Property) -> Vec<&mut Value> {
        match property {
            Property::Elasticity => match &mut self.elasticity {
                Some(e) => e.values_mut(),
                None => vec![],
            },
            Property::Expansion => match &mut self.expansion {
                Some(e) => e.alpha.values_mut().iter_mut().collect(),
                None => vec![],
            },
            Property::Conductivity => match &mut self.conductivity {
                Some(c) => c.values_mut().iter_mut().collect(),
                None => vec![],
            },
            Property::Damping => match &mut self.damping {
                Some(d) => d.values_mut(),
                None => vec![],
            },
            Property::Friction => (self.friction.iter_mut())
                .flat_map(|p| p.sticking.iter_mut().chain(&mut p.sliding))
                .collect(),
            Property::Processes => (self.processes.iter_mut())
                .flat_map(|p| &mut p.smallest_wall)
                .collect(),
            _ => self.parts_mut(property).into_iter().flatten().collect(),
        }
    }

    /// Quality and source of everything given under `property`.
    pub fn sources(&self, property: Property) -> Vec<(Quality, &str)> {
        let mut out: Vec<(Quality, &str)> = (self.values(property).into_iter())
            .map(|v| (v.quality, v.source.as_str()))
            .collect();
        match property {
            Property::SnCurve => {
                let curves = self.sn_curve.iter().chain(&self.sn_other_ratios);
                out.extend(curves.map(|c| (c.quality, c.source.as_str())));
            }
            Property::StressStrain => {
                out.extend(
                    self.stress_strain
                        .iter()
                        .map(|c| (c.quality, c.source.as_str())),
                );
            }
            Property::Magnetization => {
                let curves = self.magnetization.iter();
                out.extend(curves.map(|c| (c.quality, c.source.as_str())));
            }
            Property::SpecialLaw => {
                let law = self.special_law.iter();
                out.extend(law.map(|l| (l.quality, l.source.as_str())));
            }
            Property::BreakingByState => {
                let law = self.breaking_by_state.iter();
                out.extend(law.map(|l| (l.quality, l.source.as_str())));
            }
            Property::CreepRupture => {
                let creep = &self.creep_rupture;
                out.extend(creep.master.iter().map(|c| (c.quality, c.source.as_str())));
                out.extend(creep.tests.iter().map(|c| (c.quality, c.source.as_str())));
            }
            Property::Processes => {
                out.extend(
                    self.processes
                        .iter()
                        .map(|p| (p.quality, p.source.as_str())),
                );
            }
            _ => {}
        }
        out
    }

    /// Quality, source and note of everything given under `property`, to
    /// change; those of a curve in the order of [`Material::sources`].
    pub fn marks_mut(&mut self, property: Property) -> Vec<Mark<'_>> {
        match property {
            Property::SnCurve => (self.sn_curve.iter_mut())
                .chain(&mut self.sn_other_ratios)
                .map(|c| mark!(c))
                .collect(),
            Property::StressStrain => self.stress_strain.iter_mut().map(|c| mark!(c)).collect(),
            Property::Magnetization => self.magnetization.iter_mut().map(|c| mark!(c)).collect(),
            Property::SpecialLaw => self.special_law.iter_mut().map(|l| mark!(l)).collect(),
            Property::BreakingByState => (self.breaking_by_state.iter_mut())
                .map(|l| mark!(l))
                .collect(),
            Property::CreepRupture => {
                let creep = &mut self.creep_rupture;
                let master = creep.master.iter_mut().map(|c| mark!(c));
                master
                    .chain(creep.tests.iter_mut().map(|c| mark!(c)))
                    .collect()
            }
            Property::Processes => {
                let mut out = Vec::new();
                for p in &mut self.processes {
                    let ProcessFit {
                        quality,
                        source,
                        note,
                        smallest_wall,
                        ..
                    } = p;
                    out.push(Mark {
                        quality,
                        source,
                        note,
                    });
                    out.extend(smallest_wall.iter_mut().map(|v| mark!(v)));
                }
                out
            }
            _ => {
                let values = self.values_mut(property).into_iter();
                values.map(|v| mark!(v)).collect()
            }
        }
    }

    /// The worst quality under `property`; `None` when it is not given.
    pub fn quality(&self, property: Property) -> Option<Quality> {
        let all = self.sources(property).into_iter().map(|(q, _)| q);
        all.max_by_key(|q| q.doubt())
    }

    /// The properties with something given that is still to be checked.
    pub fn to_check(&self) -> Vec<Property> {
        let open = |p: &Property| {
            let mut all = self.sources(*p).into_iter();
            all.any(|(q, source)| is_to_check(q, source))
        };
        Property::ALL.into_iter().filter(open).collect()
    }

    /// Takes a property away.
    pub fn clear(&mut self, property: Property) {
        self.take_over(property, &Material::default());
    }

    /// Gives `property` as `from` has it, also when that is not at all.
    pub(crate) fn take_over(&mut self, property: Property, from: &Material) {
        match property {
            Property::Elasticity => self.elasticity.clone_from(&from.elasticity),
            Property::Expansion => self.expansion.clone_from(&from.expansion),
            Property::Conductivity => self.conductivity.clone_from(&from.conductivity),
            Property::Damping => self.damping.clone_from(&from.damping),
            Property::SnCurve => {
                self.sn_curve.clone_from(&from.sn_curve);
                self.sn_other_ratios.clone_from(&from.sn_other_ratios);
            }
            Property::StressStrain => self.stress_strain.clone_from(&from.stress_strain),
            Property::Magnetization => self.magnetization.clone_from(&from.magnetization),
            Property::CreepRupture => self.creep_rupture.clone_from(&from.creep_rupture),
            Property::SpecialLaw => self.special_law.clone_from(&from.special_law),
            Property::BreakingByState => {
                (self.breaking_by_state).clone_from(&from.breaking_by_state);
            }
            Property::Friction => self.friction.clone_from(&from.friction),
            Property::Processes => self.processes.clone_from(&from.processes),
            _ => {
                let parts = self.parts_mut(property).into_iter();
                for (to, from) in parts.zip(from.parts(property)) {
                    to.clone_from(from);
                }
            }
        }
    }
}
