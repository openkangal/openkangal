// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a kind of study reads from a material, and what a material lacks for
//! it (docs/design/material-data.md).

use crate::error::PropertyError;
use crate::material::Material;
use crate::property::Property;
use crate::table::check_temperature;
use crate::unit::Dimension;
use crate::value::{Data, Quality};
use crate::{DataError, Outside, ROOM_TEMPERATURE};
use std::collections::BTreeSet;
use std::fmt;

/// The kinds of study with known needs. Another kind builds its [`Needs`]
/// with [`Needs::require`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StudyKind {
    Static,
    Frequency,
    Buckling,
    /// Harmonic, transient or random response.
    Response,
    ThermalSteady,
    ThermalTransient,
    Fatigue,
    /// Static with yielding.
    Plastic,
    /// Fatigue by the strain at notches: few cycles, high stress.
    StrainFatigue,
    /// Hot parts under load for a long time.
    Creep,
    /// Large strains of rubber.
    Rubber,
    /// A crack under a load that stands still; its growth needs
    /// [`Property::CrackGrowth`] too.
    Crack,
    /// Flow without heat.
    Flow,
    /// Flow that carries heat.
    FlowHeat,
    /// The electric field of charges at rest.
    Electrostatic,
    /// The magnetic field of steady currents and magnets.
    Magnetostatic,
    /// A magnetic field that alternates.
    Alternating,
    /// Electromagnetic waves.
    Waves,
}

/// What a study uses beyond its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Extra {
    /// Gravity, acceleration or rotation as a load.
    BodyForce,
    /// A temperature that strains the body.
    Temperature,
    /// A safety factor against yielding.
    YieldSafety,
    /// A safety factor against breaking.
    BreakSafety,
    /// Heat that leaves a face as radiation.
    Radiation,
    /// An electric current that heats the body.
    Current,
}

/// The properties a study reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Needs {
    /// Without these there is no result.
    pub required: BTreeSet<Property>,
    /// Without these some results are left out.
    pub useful: BTreeSet<Property>,
    /// Read when given; without them a usual rule takes their place.
    pub refining: BTreeSet<Property>,
}

impl Needs {
    pub fn of(kind: StudyKind) -> Needs {
        use Property::*;
        let (required, useful): (&[Property], &[Property]) = match kind {
            StudyKind::Static => (&[Elasticity], &[YieldStrength]),
            StudyKind::Frequency => (&[Density, Elasticity], &[]),
            StudyKind::Buckling => (&[Elasticity], &[YieldStrength]),
            StudyKind::Response => (&[Density, Elasticity, Damping], &[YieldStrength]),
            StudyKind::ThermalSteady => (&[Conductivity], &[]),
            StudyKind::ThermalTransient => (&[Density, Conductivity, HeatCapacity], &[]),
            StudyKind::Fatigue => (&[SnCurve], &[TensileStrength]),
            StudyKind::Plastic => (&[Elasticity, StressStrain], &[]),
            StudyKind::StrainFatigue => (&[Elasticity, StrainLife], &[]),
            StudyKind::Creep => (&[CreepRupture], &[CreepRate]),
            StudyKind::Rubber => (&[Rubber], &[]),
            StudyKind::Crack => (
                &[Elasticity, FractureToughness],
                &[YieldStrength, TensileStrength],
            ),
            StudyKind::Flow => (&[Density, Viscosity], &[]),
            StudyKind::FlowHeat => (&[Density, Viscosity, Conductivity, HeatCapacity], &[]),
            // Which of them a body needs follows from whether it conducts.
            StudyKind::Electrostatic => (&[], &[DielectricStrength]),
            // Which of them follows from what the body is: iron, a magnet or
            // something else.
            StudyKind::Magnetostatic | StudyKind::Alternating => (&[], &[]),
            // A conductor or an insulator, as in an electric field.
            StudyKind::Waves => (&[], &[]),
        };
        let refining: &[Property] = match kind {
            // Concrete and glass are judged by it.
            StudyKind::Static => &[SpecialLaw],
            StudyKind::Fatigue => &[MeanSensitivity],
            StudyKind::Plastic => &[KinematicShare],
            StudyKind::StrainFatigue => &[CyclicCurve],
            StudyKind::ThermalTransient => &[LatentHeat, MeltingTemperature],
            StudyKind::Flow | StudyKind::FlowHeat => &[GasConstant],
            StudyKind::Electrostatic => &[Permittivity, Resistivity, LossTangent],
            StudyKind::Waves => &[Permittivity, LossTangent, Permeability, Resistivity],
            StudyKind::Magnetostatic => &[
                Permeability,
                Magnetization,
                Remanence,
                Coercivity,
                Resistivity,
            ],
            StudyKind::Alternating => &[Permeability, Magnetization, Resistivity],
            _ => &[],
        };
        Needs {
            required: required.iter().copied().collect(),
            useful: useful.iter().copied().collect(),
            refining: refining.iter().copied().collect(),
        }
    }

    /// The needs of a study that reads `all` where they are given.
    pub fn reading(all: &[Property]) -> Needs {
        all.iter().copied().fold(Needs::default(), Needs::refine)
    }

    pub fn with(self, extra: Extra) -> Needs {
        self.require(match extra {
            Extra::BodyForce => Property::Density,
            Extra::Temperature => Property::Expansion,
            Extra::YieldSafety => Property::YieldStrength,
            Extra::BreakSafety => Property::TensileStrength,
            Extra::Radiation => Property::Emissivity,
            Extra::Current => Property::Resistivity,
        })
    }

    pub fn require(mut self, property: Property) -> Needs {
        self = self.without(property);
        self.required.insert(property);
        self
    }

    /// Reads this too when it is given.
    pub fn refine(mut self, property: Property) -> Needs {
        if !self.reads(property) {
            self.refining.insert(property);
        }
        self
    }

    /// The study gives this itself, for example one damping ratio for all
    /// modes.
    pub fn without(mut self, property: Property) -> Needs {
        for set in [&mut self.required, &mut self.useful, &mut self.refining] {
            set.remove(&property);
        }
        self
    }

    pub fn reads(&self, property: Property) -> bool {
        let sets = [&self.required, &self.useful, &self.refining];
        sets.iter().any(|s| s.contains(&property))
    }
}

/// The temperatures of a study, in kelvin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TemperatureRange {
    min: f64,
    max: f64,
}

impl Default for TemperatureRange {
    /// Room temperature only.
    fn default() -> Self {
        TemperatureRange {
            min: ROOM_TEMPERATURE,
            max: ROOM_TEMPERATURE,
        }
    }
}

impl TemperatureRange {
    pub fn at(t: f64) -> Result<TemperatureRange, DataError> {
        TemperatureRange::between(t, t)
    }

    /// The range that holds both temperatures, in any order.
    pub fn between(a: f64, b: f64) -> Result<TemperatureRange, DataError> {
        check_temperature(a)?;
        check_temperature(b)?;
        Ok(TemperatureRange {
            min: a.min(b),
            max: a.max(b),
        })
    }

    pub fn min(&self) -> f64 {
        self.min
    }

    pub fn max(&self) -> f64 {
        self.max
    }
}

/// A range this far (K) from room temperature is worth a note when a value is
/// given without its dependence on temperature.
const CONSTANT_SPAN: f64 = 80.0;

/// What the user should know although the study can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// Useful and not given, or not at these temperatures.
    Without(Property),
    /// Only an example value.
    Example(Property),
    /// Derived by a rule, not measured.
    Estimated(Property),
    /// The end value of the table is used outside it.
    Held(Property),
    /// The table is continued outside its range.
    Extrapolated(Property),
    /// One value although the study leaves room temperature far behind.
    ConstantOverTemperature(Property),
    /// Poisson's ratio above 0.49.
    NearlyIncompressible,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::Without(p) => write!(
                f,
                "{}: not available, results that need it are left out",
                p.label()
            ),
            Note::Example(p) => write!(f, "{}: only an example value", p.label()),
            Note::Estimated(p) => write!(f, "{}: estimated, not measured", p.label()),
            Note::Held(p) => write!(
                f,
                "{}: the end value of the table is used outside it",
                p.label()
            ),
            Note::Extrapolated(p) => {
                write!(f, "{}: the table is continued outside its range", p.label())
            }
            Note::ConstantOverTemperature(p) => {
                write!(
                    f,
                    "{}: the same value at every temperature of the study",
                    p.label()
                )
            }
            Note::NearlyIncompressible => {
                write!(f, "Elasticity: the material is nearly incompressible")
            }
        }
    }
}

/// The answer of the check for a study.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Readiness {
    /// Each prevents the study: not given, not at these temperatures, or not
    /// possible.
    pub missing: Vec<PropertyError>,
    pub notes: Vec<Note>,
}

impl Readiness {
    pub fn is_ready(&self) -> bool {
        self.missing.is_empty()
    }
}

impl Material {
    /// What is missing for a study with `needs` at the temperatures `range`.
    pub fn check_for(&self, needs: &Needs, range: TemperatureRange) -> Readiness {
        let mut out = Readiness::default();
        for &p in &needs.required {
            match self.usable(p, range) {
                Ok(()) => self.notes(p, range, &mut out.notes),
                Err(e) => out.missing.push(e),
            }
        }
        for &p in &needs.useful {
            match self.usable(p, range) {
                Ok(()) => self.notes(p, range, &mut out.notes),
                Err(_) => out.notes.push(Note::Without(p)),
            }
        }
        // One that is given and cannot be used would be left out in silence.
        for &p in needs.refining.iter().filter(|p| self.has(**p)) {
            match self.usable(p, range) {
                Ok(()) => self.notes(p, range, &mut out.notes),
                Err(_) => out.notes.push(Note::Without(p)),
            }
        }
        out
    }

    /// Tries the ends of the range and every point inside, also between them.
    fn usable(&self, p: Property, range: TemperatureRange) -> Result<(), PropertyError> {
        let mut at = vec![range.min];
        let inside = |t: &f64| *t > range.min && *t < range.max;
        at.extend(self.points_of(p).into_iter().filter(inside));
        at.push(range.max);
        for w in at.windows(2) {
            self.try_at(p, w[0])?;
            self.try_at(p, 0.5 * (w[0] + w[1]))?;
        }
        self.try_at(p, range.max)
    }

    /// The same at every temperature? A law, as that of a gas, is not.
    fn is_one_number(&self, p: Property) -> bool {
        let by_law = match p {
            Property::Density => self.density.is_none(),
            Property::Viscosity => self.viscosity.is_none(),
            _ => false,
        };
        !by_law && self.points_of(p).is_empty()
    }

    fn notes(&self, p: Property, range: TemperatureRange, out: &mut Vec<Note>) {
        match self.quality(p) {
            Some(Quality::Example) => out.push(Note::Example(p)),
            Some(Quality::Estimated) => out.push(Note::Estimated(p)),
            _ => {}
        }
        let (mut held, mut extrapolated) = (false, false);
        for v in self.values(p) {
            let Data::Table(t) = &v.data else { continue };
            let k = t.kelvins();
            let (Some(&first), Some(&last)) = (k.first(), k.last()) else {
                continue;
            };
            if range.min < first - 1e-6 || range.max > last + 1e-6 {
                held |= t.outside == Outside::Hold;
                extrapolated |= t.outside == Outside::Extrapolate;
            }
        }
        if held {
            out.push(Note::Held(p));
        }
        if extrapolated {
            out.push(Note::Extrapolated(p));
        }
        let far = range.max > ROOM_TEMPERATURE + CONSTANT_SPAN
            || range.min < ROOM_TEMPERATURE - CONSTANT_SPAN;
        if far && p.varies_with_heat() && self.is_one_number(p) {
            out.push(Note::ConstantOverTemperature(p));
        }
        if p == Property::Elasticity {
            let poisson = self.values(p).into_iter().any(|v| {
                v.unit.dimension() == Dimension::Ratio
                    && !self.is_directional(p)
                    && [range.min, range.max]
                        .iter()
                        .any(|&t| v.at(t, Dimension::Ratio).is_ok_and(|nu| nu > 0.49))
            });
            if poisson {
                out.push(Note::NearlyIncompressible);
            }
        }
    }

    /// The numbers a study with `needs` reads, without names, sources and
    /// notes: what its stamp depends on. Equal materials give equal texts.
    pub fn stamp_text(&self, needs: &Needs) -> String {
        let mut m = Material::default();
        for p in Property::ALL.into_iter().filter(|p| needs.reads(*p)) {
            m.take_over(p, self);
        }
        m.forget_sources();
        // Cannot fail: plain structs with text keys. Numbers that are not
        // finite become null, which still is a stable text.
        serde_json::to_string(&m).unwrap_or_default()
    }

    fn forget_sources(&mut self) {
        for p in Property::ALL {
            for mark in self.marks_mut(p) {
                *mark.quality = Quality::default();
                mark.source.clear();
                mark.note.clear();
            }
        }
    }
}
