// SPDX-License-Identifier: AGPL-3.0-or-later
//! The law as values of a material, each with its source.

use super::fitted::Law;
use super::MaterialFromTest;
use crate::material::Shelf;
use kangal_calibrate::relaxation::Series;
use kangal_calibrate::shifted::Shift;
use kangal_matdata::curve::{AfterEnd, CurveAt, StrainMeasure, StrainPart};
use kangal_matdata::{
    CreepRate, LawKind, LawNumber, Material, Quality, Relaxation, Rubber, Slot, SpecialLaw,
    StressStrain, TemperatureUnit, Unit, Value,
};

const OGDEN: [[Slot; 2]; 3] = [
    [Slot::RubberM1, Slot::RubberA1],
    [Slot::RubberM2, Slot::RubberA2],
    [Slot::RubberM3, Slot::RubberA3],
];
const RELAXATION: [[Slot; 2]; 6] = [
    [Slot::RelaxShare1, Slot::RelaxTime1],
    [Slot::RelaxShare2, Slot::RelaxTime2],
    [Slot::RelaxShare3, Slot::RelaxTime3],
    [Slot::RelaxShare4, Slot::RelaxTime4],
    [Slot::RelaxShare5, Slot::RelaxTime5],
    [Slot::RelaxShare6, Slot::RelaxTime6],
];
/// Rubber keeps its volume nearly; what is not measured is taken as this
/// many times the shear modulus.
const BULK_OVER_SHEAR: f64 = 1000.0;

fn write_series(
    m: &mut Material,
    own: &Series,
    value: &dyn Fn(f64, Unit) -> Value,
) -> Result<(), kangal_matdata::SlotError> {
    m.relaxation = Relaxation::default();
    for ([share, time], [s, t]) in RELAXATION.into_iter().zip(&own.branches) {
        m.set_slot(share, Some(value(*s, Unit::One)))?;
        m.set_slot(time, Some(value(*t, Unit::Second)))?;
    }
    Ok(())
}

impl MaterialFromTest {
    /// Why OK cannot keep the law.
    pub(super) fn refusal(&self) -> Option<&'static str> {
        if self.fitted.law.is_none() {
            return Some("err_mt_no_law");
        }
        if self.source.trim().is_empty() {
            return Some("err_mt_source");
        }
        (self.into == 0 && self.name.trim().is_empty()).then_some("err_mt_name")
    }

    /// Writes the law into the material.
    pub(super) fn store(&mut self) -> Result<(), &'static str> {
        if let Some(why) = self.refusal() {
            return Err(why);
        }
        let place = self.into.checked_sub(1).and_then(|k| self.places.get(k));
        let (shelf, mut m) = match place {
            Some((shelf, name)) => {
                let found = self.library.on(*shelf).iter().find(|m| m.name == *name);
                (*shelf, found.ok_or("err_mt_gone")?.clone())
            }
            None => {
                let name = self.name.trim();
                // Nothing that is there is replaced by a new one.
                if self.library.place_of(name).is_some() {
                    return Err("err_material_name_taken");
                }
                (Shelf::Own, Material::new(name, self.family))
            }
        };
        self.write(&mut m).map_err(|_| "err_material_values")?;
        self.library.put_on(shelf, m)
    }

    fn write(&self, m: &mut Material) -> Result<(), kangal_matdata::SlotError> {
        let Some(law) = &self.fitted.law else {
            return Ok(());
        };
        let source = self.source.trim();
        let note = format!("{}, fitted: {}", law.name(), self.fitted.off);
        let value = |v: f64, unit| {
            Value::constant(v, unit)
                .sourced(Quality::Measured, source)
                .note(&note)
        };
        let read = |v: f64| Value::constant(v, Unit::MPa).sourced(Quality::Measured, source);
        match law {
            Law::Metal(own) => {
                if own.young_measured || !m.has(kangal_matdata::Property::Elasticity) {
                    let young = match own.young_measured {
                        true => read(own.young),
                        false => Value::constant(own.young, Unit::MPa),
                    };
                    m.set_slot(Slot::Young, Some(young))?;
                }
                m.set_slot(Slot::Yield, Some(read(own.proof)))?;
                m.set_slot(Slot::Tensile, Some(read(own.strength)))?;
                let kelvin = TemperatureUnit::Celsius.to_kelvin(self.test().celsius);
                let curve = CurveAt {
                    temperature: Some(kelvin),
                    points: own.curve.clone(),
                };
                self.keep_curve(m, curve, note);
            }
            Law::Rubber(own) => {
                m.rubber = Rubber::default();
                let c = &own.constants;
                let plain = [
                    (Slot::RubberC10, c.c10),
                    (Slot::RubberC01, c.c01),
                    (Slot::RubberC20, c.c20),
                    (Slot::RubberC30, c.c30),
                ];
                for (slot, v) in plain.into_iter().filter(|p| p.1 != 0.0) {
                    m.set_slot(slot, Some(value(v, Unit::MPa)))?;
                }
                for ([shear, exponent], [v, a]) in OGDEN.into_iter().zip(&c.ogden) {
                    m.set_slot(shear, Some(value(*v, Unit::MPa)))?;
                    m.set_slot(exponent, Some(value(*a, Unit::One)))?;
                }
                let bulk = match self.wishes.bulk > 0.0 {
                    true => read(self.wishes.bulk),
                    false => Value::constant(BULK_OVER_SHEAR * c.shear(), Unit::MPa).sourced(
                        Quality::Estimated,
                        "A thousand times the shear modulus; not measured",
                    ),
                };
                m.set_slot(Slot::RubberBulk, Some(bulk))?;
            }
            Law::Relaxation(own) => write_series(m, own, &value)?,
            Law::Shifted(own) => {
                write_series(m, &own.series, &value)?;
                let from = TemperatureUnit::Celsius.of_kelvin(own.from);
                m.set_slot(Slot::RelaxShiftFrom, Some(value(from, Unit::DegreeC)))?;
                match own.shift {
                    Shift::Wlf { c1, c2 } => {
                        m.set_slot(Slot::RelaxShift1, Some(value(c1, Unit::One)))?;
                        m.set_slot(Slot::RelaxShift2, Some(value(c2, Unit::Kelvin)))?;
                    }
                    Shift::Energy(energy) => {
                        let energy = value(1e-3 * energy, Unit::KJPerMol);
                        m.set_slot(Slot::RelaxShiftEnergy, Some(energy))?;
                    }
                }
            }
            Law::Loops(own) => {
                let mut law = SpecialLaw::new(LawKind::DriftingYield);
                let mut give = |key: String, v: f64| {
                    law.numbers.insert(key, LawNumber::One(v));
                };
                give("first".into(), own.first);
                for (k, [stiffness, forgets]) in (1..).zip(&own.middles) {
                    give(format!("stiffness{k}"), *stiffness);
                    give(format!("forgets{k}"), *forgets);
                }
                law.quality = Quality::Measured;
                law.source = source.to_owned();
                law.note = note;
                m.special_law = Some(law);
            }
            Law::Creep(own) => {
                m.creep_rate = CreepRate::default();
                let all = [
                    (Slot::CreepFactor, own.log_factor, Unit::One),
                    (Slot::CreepStressExponent, own.stress_exponent, Unit::One),
                    (Slot::CreepActivation, 1e-3 * own.activation, Unit::KJPerMol),
                    (Slot::CreepTimeExponent, own.time_exponent, Unit::One),
                ];
                for (slot, v, unit) in all {
                    m.set_slot(slot, Some(value(v, unit)))?;
                }
            }
        }
        Ok(())
    }

    /// Puts the curve beside those at other temperatures, when they are
    /// curves of the same measure; else it takes their place.
    fn keep_curve(&self, m: &mut Material, curve: CurveAt, note: String) {
        let fits = |c: &StressStrain| {
            c.measure == StrainMeasure::True
                && c.strain == StrainPart::Plastic
                && c.unit == Unit::MPa
                && c.curves.iter().all(|c| c.temperature.is_some())
        };
        let source = self.source.trim().to_owned();
        let old = m.stress_strain.take().filter(fits);
        let mut out = old.unwrap_or(StressStrain {
            measure: StrainMeasure::True,
            strain: StrainPart::Plastic,
            unit: Unit::MPa,
            after_end: AfterEnd::Refuse,
            curves: Vec::new(),
            quality: Quality::Measured,
            source: String::new(),
            note: String::new(),
        });
        let same = |c: &CurveAt| c.temperature == curve.temperature;
        out.curves.retain(|c| !same(c));
        let others = !out.curves.is_empty();
        out.curves.push(curve);
        let kelvin = |c: &CurveAt| c.temperature.unwrap_or(0.0);
        out.curves.sort_by(|a, b| kelvin(a).total_cmp(&kelvin(b)));
        // Curves of several tests keep all their sources.
        let joined = |old: &str, new: &str| match others && !old.is_empty() && old != new {
            true => format!("{old}; {new}"),
            false => new.to_owned(),
        };
        out.source = joined(&out.source, &source);
        out.note = joined(&out.note, &note);
        m.stress_strain = Some(out);
    }
}
