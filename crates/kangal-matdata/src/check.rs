// SPDX-License-Identifier: AGPL-3.0-or-later
//! Is a material possible, and is it plausible? Errors keep a material out of
//! a library; doubts are shown (docs/design/material-data.md).

use crate::error::DataError;
use crate::material::Material;
use crate::property::Property;
use crate::unit::Dimension;
use crate::value::{Quality, Value};
use crate::ROOM_TEMPERATURE;
use std::fmt;

/// Something possible but unusual.
#[derive(Clone, Debug, PartialEq)]
pub enum Doubt {
    /// Far from any known material: often a wrong unit. In interface units.
    Unusual { value: f64, dimension: Dimension },
    /// Poisson's ratio below zero.
    Auxetic(f64),
    /// Above 0.49: ordinary solid elements lock.
    NearlyIncompressible(f64),
    /// Yielding above the strength, at this temperature (K).
    YieldAboveTensile(f64),
    /// The stiffness rises with the temperature, from this one on (K).
    StiffensWithHeat(f64),
    /// Of use above the temperature that melts it.
    UsedAboveMelting,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    Wrong(DataError),
    Doubtful(Doubt),
}

/// One remark; `property` is `None` for the material as a whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub property: Option<Property>,
    pub problem: Problem,
}

impl Finding {
    pub fn is_error(&self) -> bool {
        matches!(self.problem, Problem::Wrong(_))
    }
}

impl fmt::Display for Doubt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Doubt::Unusual { value, dimension } => write!(
                f,
                "{value} {} is far from any known material, check the unit",
                dimension.interface_unit()
            ),
            Doubt::Auxetic(v) => write!(f, "a Poisson's ratio of {v} is unusual"),
            Doubt::NearlyIncompressible(v) => write!(
                f,
                "with a Poisson's ratio of {v} the material is nearly incompressible"
            ),
            Doubt::YieldAboveTensile(t) => {
                write!(f, "above the tensile strength at {t} K")
            }
            Doubt::StiffensWithHeat(t) => write!(f, "the stiffness rises with heat from {t} K"),
            Doubt::UsedAboveMelting => write!(f, "above the melting temperature"),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(p) = self.property {
            write!(f, "{}: ", p.label())?;
        }
        match &self.problem {
            Problem::Wrong(e) => e.fmt(f),
            Problem::Doubtful(d) => d.fmt(f),
        }
    }
}

/// The span of known materials, wide, in interface units.
fn usual(property: Property) -> Option<(f64, f64)> {
    match property {
        // Foam to osmium.
        Property::Density => Some((5e-9, 23_000e-9)),
        Property::YieldStrength
        | Property::TensileStrength
        | Property::CompressiveStrength
        | Property::StrengthByDirection => Some((0.01, 20_000.0)),
        Property::Expansion => Some((-2e-5, 1e-3)),
        // Aerogel to diamond.
        Property::Conductivity => Some((0.005, 3_000.0)),
        Property::HeatCapacity => Some((50e3, 15_000e3)),
        // Hydrogen to thick oil in the cold.
        Property::Viscosity => Some((1e-12, 1e-2)),
        Property::GasConstant => Some((20e3, 5_000e3)),
        // K: helium stays a gas; carbon stays solid longest.
        Property::MeltingTemperature | Property::ServiceTemperature => Some((10.0, 4_300.0)),
        // Heavy metals to lithium, mJ/kg.
        Property::LatentHeat => Some((5e6, 2e9)),
        // Pure copper in liquid nitrogen and colder to dry polymers, ohm mm.
        Property::Resistivity => Some((1e-7, 1e22)),
        // A gas to the strongest ceramics of capacitors.
        Property::Permittivity => Some((1.0, 3e4)),
        // Sapphire in the cold to salt water.
        Property::LossTangent => Some((1e-7, 100.0)),
        // Cast iron and glassy plastics to lead and polyethylene.
        Property::BreakingStrain => Some((1e-4, 10.0)),
        // Annealed copper to hard sheet that hardly bends.
        Property::LeastBend => Some((0.01, 50.0)),
        // Thin air to films of a few micrometres, V/mm.
        Property::DielectricStrength => Some((100.0, 1e6)),
        // A superconductor has none; the softest alloys.
        Property::Permeability => Some((0.99, 1e6)),
        // Weak ferrite to the strongest magnets, V·s/mm².
        Property::Remanence => Some((0.05e-6, 1.6e-6)),
        // AlNiCo to samarium cobalt in the cold, A/mm.
        Property::Coercivity => Some((10.0, 4_000.0)),
        // Glass to tough steel, 0.1 to 500 MPa.m^0.5.
        Property::FractureToughness => Some((3.0, 16_000.0)),
        _ => None,
    }
}

/// The span of known Young's and shear moduli, MPa: soft gel to diamond.
const MODULI: (f64, f64) = (1e-3, 1.3e6);

impl Material {
    /// Everything wrong or doubtful in the values given. What is not given is
    /// no finding here: that depends on the study
    /// ([`Material::check_for`]).
    pub fn check(&self) -> Vec<Finding> {
        let mut out = Vec::new();
        if self.name.trim().is_empty() {
            out.push(Finding {
                property: None,
                problem: Problem::Wrong(DataError::NoName),
            });
        }
        for p in Property::ALL.into_iter().filter(|p| self.has(*p)) {
            let mut problems = Vec::new();
            self.check_property(p, &mut problems);
            out.extend(problems.into_iter().map(|problem| Finding {
                property: Some(p),
                problem,
            }));
        }
        out
    }

    /// The first error of [`Material::check`].
    pub fn first_error(&self) -> Option<Finding> {
        self.check().into_iter().find(Finding::is_error)
    }

    fn check_property(&self, p: Property, out: &mut Vec<Problem>) {
        let nameless = |(q, s): &(Quality, &str)| *q == Quality::Standard && s.trim().is_empty();
        if self.sources(p).iter().any(nameless) {
            out.push(Problem::Wrong(DataError::NoSource));
        }
        let at = self.probes(p);
        // Each value by itself first: a broken table of one value is then not
        // hidden by a temperature another value does not cover.
        if let Some(e) = self.values(p).into_iter().find_map(broken) {
            out.push(Problem::Wrong(e));
            return;
        }
        let errors: Vec<DataError> = at
            .iter()
            .filter_map(|&t| self.try_at(p, t).err())
            .map(|e| e.error)
            .collect();
        // Temperatures only some of the values cover are a gap, found by the
        // check for a study; if no temperature works, that is an error here.
        let gap = |e: &DataError| matches!(e, DataError::OutsideTable { .. });
        if let Some(e) = errors.iter().find(|e| !gap(e)) {
            out.push(Problem::Wrong(e.clone()));
            return;
        }
        if errors.len() == at.len() {
            out.extend(errors.into_iter().next().map(Problem::Wrong));
            return;
        }
        self.doubts(p, &at, out);
    }

    /// The temperatures to try: every point and the middle between two; room
    /// temperature when there is none.
    fn probes(&self, p: Property) -> Vec<f64> {
        let mut at = self.points_of(p);
        if p == Property::StressStrain && at.is_empty() {
            at = self.points_of(Property::Elasticity);
        }
        if at.is_empty() {
            return vec![ROOM_TEMPERATURE];
        }
        let middles: Vec<f64> = at.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect();
        at.extend(middles);
        at.sort_by(f64::total_cmp);
        at
    }

    fn doubts(&self, p: Property, at: &[f64], out: &mut Vec<Problem>) {
        let mut doubt = |d: Doubt| out.push(Problem::Doubtful(d));
        for v in self.values(p) {
            let dimension = v.unit.dimension();
            let found: Vec<f64> = at.iter().filter_map(|&t| v.at(t, dimension).ok()).collect();
            let span = match (p, dimension) {
                (Property::Elasticity, Dimension::Stress) => Some(MODULI),
                (Property::Elasticity, _) => None,
                // Of the law of Sutherland the viscosity alone.
                (Property::Viscosity, d) if d != Dimension::Viscosity => None,
                _ => usual(p),
            };
            if let Some((lo, hi)) = span {
                if let Some(&value) = found.iter().find(|x| !(lo..=hi).contains(*x)) {
                    doubt(Doubt::Unusual { value, dimension });
                }
            }
        }
        match p {
            Property::Elasticity => {
                let read = |t: &f64| self.isotropic_at(*t).ok().map(|(e, nu)| (*t, e, nu));
                let values: Vec<(f64, f64, f64)> = at.iter().filter_map(read).collect();
                if let Some(v) = values.iter().find(|v| v.2 < 0.0) {
                    doubt(Doubt::Auxetic(v.2));
                }
                if let Some(v) = values.iter().find(|v| v.2 > 0.49) {
                    doubt(Doubt::NearlyIncompressible(v.2));
                }
                if let Some(w) = values.windows(2).find(|w| w[1].1 > w[0].1 * 1.000_001) {
                    doubt(Doubt::StiffensWithHeat(w[0].0));
                }
            }
            Property::YieldStrength => {
                let mut at = at.to_vec();
                at.extend(self.points_of(Property::TensileStrength));
                let above = at.into_iter().find(|&t| {
                    match (self.yield_strength_at(t), self.tensile_strength_at(t)) {
                        (Ok(y), Ok(m)) => y > m,
                        _ => false,
                    }
                });
                if let Some(t) = above {
                    doubt(Doubt::YieldAboveTensile(t));
                }
            }
            Property::ServiceTemperature => {
                let pair = (self.service_temperature(), self.melting_temperature());
                if matches!(pair, (Ok(used), Ok(melts)) if used > melts) {
                    doubt(Doubt::UsedAboveMelting);
                }
            }
            _ => {}
        }
    }
}

/// What is wrong with a value whatever the temperature.
fn broken(v: &Value) -> Option<DataError> {
    match &v.data {
        crate::value::Data::Constant(c) => (!c.is_finite()).then_some(DataError::NotANumber),
        crate::value::Data::Table(t) => t.check().err(),
    }
}
