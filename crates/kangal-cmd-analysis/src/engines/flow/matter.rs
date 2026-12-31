// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a fluid follows its temperature, and what the bodies beside it are made of, from
//! the materials of the document (docs/design/fluids-that-change.md).

use super::input::{faces, refused};
use super::{BodyOf, Job};
use crate::analysis::{FlowShear, Flowing, HeatPass, Load, Medium, ShearLaw};
use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::flow::{
    Between, BodyMatter, Boils, Changes, Conducts, Fluid, InBodies, Matter, OverTemperature, Shear,
    Shifts, Swells,
};
use kangal_analysis::AnalysisError;
use kangal_matdata::Property;
use std::sync::Arc;

/// Rows between the ends of what is known of a fluid or a solid.
const STEPS: usize = 200;
/// m² K/W: no heat passes.
const SHUT: f64 = 1e9;
/// mJ/(kg K) to J/(kg K), and mm to m.
const MILLI: f64 = 1e-3;
/// kg/mm³ to kg/m³.
const PER_M3: f64 = 1e9;

pub(super) fn matter(own: &Flowing) -> Result<Matter, AnalysisError> {
    let mut out = Matter {
        rubs_warm: own.rubs_warm && own.takes_warmth(),
        boils: boils(own),
        ..Matter::default()
    };
    if let Some(shear) = own.sheared() {
        out.changes = sheared(own, &shear);
        return Ok(out);
    }
    if !own.takes_warmth() {
        return Ok(out);
    }
    let known = over_temperature(own);
    if !own.follows_warmth() {
        out.known = known;
        return Ok(out);
    }
    let name = own.medium.in_library().unwrap_or_default();
    let known = known.ok_or_else(|| {
        refused(format!(
            "{name}: its values are not known over the temperature, so they cannot follow it"
        ))
    })?;
    out.changes = Changes {
        warmth: Some(known),
        swells: match own.medium.is_gas() {
            true => Swells::Gas,
            false => Swells::Liquid,
        },
        ..Changes::default()
    };
    Ok(out)
}

/// 1/s: as thick as it is sheared so fast a liquid begins, before its flow is known.
const FIRST_RATE: f64 = 10.0;
/// Its viscosity over the temperature is known for so many times that it halves.
const HALVINGS: f64 = 10.0;

fn law(s: &FlowShear) -> Shear {
    let exponent = s.exponent;
    match s.law {
        ShearLaw::Powers => Shear::Power {
            yields: s.yields,
            factor: s.factor,
            exponent,
            // A liquid that thickens is the thickest where it is the fastest.
            most: match exponent > 1.0 {
                true => s.factor * MOST_THICKENED + s.yields / s.slowest,
                false => s.yields / s.slowest + s.factor * s.slowest.powf(exponent - 1.0),
            },
        },
        ShearLaw::Melt => Shear::Melt {
            rest: s.rest,
            limit: s.limit,
            exponent,
        },
        ShearLaw::Between => Shear::Between {
            rest: s.rest,
            fast: s.fast,
            time: s.time,
            exponent,
        },
    }
}

/// A liquid that thickens gets so many times as thick as at 1/s, and no thicker.
const MOST_THICKENED: f64 = 1000.0;

pub(super) fn thick_at_first(s: &FlowShear) -> f64 {
    law(s).viscosity(FIRST_RATE)
}

fn sheared(own: &Flowing, s: &FlowShear) -> Changes {
    let Medium::Own(f) = own.medium else {
        return Changes::default();
    };
    let follows = own.takes_warmth() && s.halves > 0.0;
    let warmth = follows.then(|| {
        let far = (HALVINGS * s.halves).min(0.99 * (own.temperature + ZERO_CELSIUS));
        let at = |celsius: f64| Fluid {
            density: f.density,
            viscosity: thick_at_first(s) * ((own.temperature - celsius) / s.halves).exp2(),
            conductivity: f.conductivity,
            heat_capacity: f.heat_capacity,
            expansion: f.expansion,
        };
        let range = [own.temperature - far, own.temperature + far];
        OverTemperature::new(range, STEPS, at).map(Arc::new)
    });
    Changes {
        warmth: warmth.flatten(),
        swells: Swells::No,
        shear: Some(law(s)),
        shifts: match s.law {
            ShearLaw::Melt => Shifts::Rate,
            _ => Shifts::Viscosity,
        },
    }
}

/// The values of a fluid of the library at the pressure of the study, over °C.
fn over_temperature(own: &Flowing) -> Option<Arc<OverTemperature>> {
    let known = kangal_matdata::builtin::find(own.medium.in_library()?)?;
    let [low, high] = inside(known.fluid_range()?);
    // What is not known is no number, and refused by the table.
    let at = |celsius: f64| {
        let kelvin = (celsius + ZERO_CELSIUS).clamp(low, high);
        let state = known.fluid_at(kelvin, own.pressure).ok();
        let of = |v: Option<f64>| v.unwrap_or(f64::NAN);
        Fluid {
            density: of(state.map(|s| s.density)),
            viscosity: of(state.map(|s| s.viscosity)),
            conductivity: of(state.and_then(|s| s.conductivity)),
            heat_capacity: of(state.and_then(|s| s.heat_capacity)),
            expansion: 0.0,
        }
    };
    OverTemperature::new([low - ZERO_CELSIUS, high - ZERO_CELSIUS], STEPS, at).map(Arc::new)
}

/// Of a liquid of the library: for own values no pressure is asked for.
fn boils(own: &Flowing) -> Option<Boils> {
    if own.medium.is_gas() || own.medium.in_library().is_none() {
        return None;
    }
    let below = match own.medium {
        Medium::Water => kangal_matdata::water_vapour_pressure(own.temperature + ZERO_CELSIUS),
        _ => None,
    };
    Some(Boils {
        below,
        around: own.pressure,
    })
}

/// The bodies heat runs through.
pub(super) fn in_bodies(
    job: &Job,
    own: &Flowing,
    bodies: &[BodyOf],
) -> Result<InBodies, AnalysisError> {
    let of = |b: &BodyOf| body(job, b, own.time.is_some());
    Ok(InBodies {
        bodies: bodies.iter().map(of).collect::<Result<_, _>>()?,
        between: between(job, own, bodies)?,
        made: made(job, bodies),
        begins: own.time.and_then(|t| t.bodies_at),
    })
}

fn body(job: &Job, b: &BodyOf, over_time: bool) -> Result<BodyMatter, AnalysisError> {
    let own = b.material.as_ref();
    let own = own.ok_or_else(|| refused(format!("{} has no material", b.name)))?;
    let data = own.full_data();
    let kelvin = job.kelvin();
    let conductivity = |t: f64| data.conductivity_at(t).map(|k| k[0]);
    let [k, across, through] = data
        .conductivity_at(kelvin)
        .map_err(|e| refused(format!("{}: {e}", own.name)))?;
    if (k - across).abs().max((k - through).abs()) > 1e-6 * k {
        return Err(refused(format!(
            "{} conducts heat differently in each direction, which a flow with heat in the \
             bodies does not know",
            own.name
        )));
    }
    // Steady nothing asks for the capacity.
    let capacity = |t: f64| match data.heat_capacity_at(t) {
        Ok(c) => Ok(MILLI * c),
        Err(_) if !over_time => Ok(1.0),
        Err(e) => Err(e),
    };
    let density = PER_M3 * own.density_per_mm3();
    let solid = Conducts {
        density,
        heat_capacity: capacity(kelvin).map_err(|e| refused(format!("{}: {e}", own.name)))?,
        conductivity: k,
        source: 0.0,
    };
    let points = |p: Property| data.points_of(p);
    let range = common(&[
        points(Property::Conductivity),
        points(Property::HeatCapacity),
    ]);
    let warms = range.and_then(|[low, high]| {
        let at = |celsius: f64| {
            let t = (celsius + ZERO_CELSIUS).clamp(low, high);
            Fluid {
                density,
                // Asked of a fluid only.
                viscosity: 1.0,
                conductivity: conductivity(t).unwrap_or(f64::NAN),
                heat_capacity: capacity(t).unwrap_or(f64::NAN),
                expansion: 0.0,
            }
        };
        OverTemperature::new([low - ZERO_CELSIUS, high - ZERO_CELSIUS], STEPS, at)
    });
    Ok(BodyMatter {
        solid,
        warms: warms.map(Arc::new),
    })
}

/// The temperatures all tables know; those with less than two points know all.
fn common(tables: &[Vec<f64>]) -> Option<[f64; 2]> {
    let ends = tables.iter().filter(|t| t.len() > 1);
    let ends = ends.filter_map(|t| Some([*t.first()?, *t.last()?]));
    let both = |a: [f64; 2], b: [f64; 2]| [a[0].max(b[0]), a[1].min(b[1])];
    ends.reduce(both)
        .filter(|[low, high]| low < high)
        .map(inside)
}

/// Not quite to the ends of a table: from one scale to another they are rounded, and a hair
/// beyond them a table knows nothing.
fn inside([low, high]: [f64; 2]) -> [f64; 2] {
    const HAIR: f64 = 1e-6;
    [low + HAIR, high - HAIR]
}

/// What holds the heat up where two bodies touch, as their connections say.
fn between(job: &Job, own: &Flowing, bodies: &[BodyOf]) -> Result<Vec<Between>, AnalysisError> {
    let mut out = Vec::new();
    for c in &job.a.connections {
        if !c.on || !c.behaviour.is_contact() {
            continue;
        }
        let side = |s: &crate::analysis::Side| {
            let on = job.a.with_groups(&s.faces, &s.groups);
            let mut found: Vec<usize> = faces(bodies, &on).iter().map(|f| f.body).collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        let resists = match c.heat {
            HeatPass::Perfect => continue,
            HeatPass::Conductance(h) if h > 0.0 => 1.0 / h,
            HeatPass::Conductance(_) => SHUT,
            HeatPass::Air(thick) => MILLI * thick / air(own.temperature)?,
            HeatPass::Filled { thick, conducts } => MILLI * thick / conducts,
            HeatPass::Pressed(_) => {
                return Err(refused(format!(
                    "{}: a flow does not know faces of bare metal pressed on each other: give a \
                     conductance",
                    c.name
                )))
            }
            HeatPass::Radiation { .. } => {
                return Err(refused(format!(
                    "{}: a flow does not know radiation between the sides of a connection: give a \
                     conductance",
                    c.name
                )))
            }
        };
        for a in side(&c.first) {
            for b in side(&c.second) {
                if a != b {
                    out.push(Between {
                        bodies: [a, b],
                        resists,
                    });
                }
            }
        }
    }
    Ok(out)
}

/// The conductivity of still air, W/(m K).
fn air(celsius: f64) -> Result<f64, AnalysisError> {
    let air = kangal_matdata::builtin::find("Air");
    let k = air.and_then(|a| a.conductivity_at(celsius + ZERO_CELSIUS).ok());
    k.map(|k| k[0])
        .ok_or_else(|| refused("the layer of air between two bodies is too warm or too cold"))
}

/// The heat made in the bodies each source stands on; one without faces is in all.
fn made(job: &Job, bodies: &[BodyOf]) -> Vec<(Vec<usize>, f64)> {
    let of = |l: &crate::analysis::Item<Load>| {
        let Load::HeatSource(watt) = l.what else {
            return None;
        };
        let on = faces(bodies, &job.a.with_groups(&l.supports, &l.groups));
        let mut on: Vec<usize> = on.iter().map(|f| f.body).collect();
        on.sort_unstable();
        on.dedup();
        Some((on, watt))
    };
    job.study.loads.iter().filter_map(of).collect()
}
