// SPDX-License-Identifier: AGPL-3.0-or-later
//! Magnetic Field study (docs/design/electro.md): coils, currents and magnets,
//! the field in the bodies and in the room around. What it asks for and gives
//! is `kangal_model::analysis::MAGNETIC`.

mod outcome;
mod window;

pub(super) use window::{CIRCUIT, WINDOW};

use super::room::{meshes, on_bodies, space_room};
use crate::analysis::{Item, Load as Kept, Settings, Study, MAGNETIC};
use crate::engines::field_finer::{asked, told};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use glam::DVec3;
use kangal_analysis::electro::{
    compute_magnetic, compute_magnetic_finer, Before, CircuitCase, MagneticBody, MagneticCase,
    MagneticExtra, MagneticGives, MagneticLaw, MagneticSource, Magnetized, SheetGrain, SheetStack,
    Stretches, Way,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, MeshSpec, Watch};
use kangal_matdata::{Family, Material as Data, Property, PropertyError};

struct MagneticEngine;

/// V·s/mm² in a T.
pub(in crate::forms) const TESLA: f64 = 1e-6;
const MILLIONTH: f64 = 1e-6;

fn magnetized(way: &str) -> Magnetized {
    Magnetized::Along(match way {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        "z" => DVec3::Z,
        "minus_x" => DVec3::NEG_X,
        "minus_y" => DVec3::NEG_Y,
        "minus_z" => DVec3::NEG_Z,
        "from_axis" => return Magnetized::FromAxis,
        "to_axis" => return Magnetized::ToAxis,
        _ => return Magnetized::OutOfFace,
    })
}

/// What a load gives; `None` for one of another kind.
pub(in crate::forms) fn gives(load: &Kept) -> Option<MagneticGives> {
    let Kept::Form(f) = load else { return None };
    let s: &Settings = &f.settings;
    let [coil, enters, leaves, magnet] = [0, 1, 2, 3].map(|i| MAGNETIC.loads[i].id);
    Some(match f.of.id {
        id if id == coil => {
            let way = match s.chosen("way") {
                "solid" => Way::Solid,
                _ => Way::Wound,
            };
            MagneticGives::Coil {
                current: turned(s) * s.get("current"),
                turns: s.get("turns"),
                way,
                filled: s.get("filled"),
            }
        }
        id if id == enters => MagneticGives::In(s.get("current")),
        id if id == leaves => MagneticGives::Out,
        id if id == magnet => {
            let own = s.get("remanence");
            MagneticGives::Magnet {
                way: magnetized(s.chosen("way")),
                remanence: (own > 0.0).then_some(TESLA * own),
            }
        }
        _ => return None,
    })
}

/// 1, or -1 of a coil that is wound the other way round.
pub(in crate::forms) fn turned(s: &Settings) -> f64 {
    if s.is_on("turned") {
        -1.0
    } else {
        1.0
    }
}

/// A circuit with the settings `s` through the bodies `on`, of what a steady
/// one has.
pub(in crate::forms) fn circuit(name: &str, on: Vec<BodyFace>, s: &Settings) -> CircuitCase {
    CircuitCase {
        name: name.to_owned(),
        on,
        voltage: s.get("voltage"),
        ahead: 0.0,
        resistance: s.get("resistance"),
        inductance: 0.0,
        capacitance: None,
        beside: s.chosen("joined") == "beside",
    }
}

/// Iron that gets longer along its flux.
fn stretches(name: &str, on: Vec<BodyFace>, s: &Settings, bodies: &[BodyOf]) -> Stretches {
    let elastic = |b: &BodyOf| {
        let own = b.material.as_deref();
        own.map_or([0.0; 2], |m| [m.young_modulus, m.poisson_ratio])
    };
    Stretches {
        name: name.to_owned(),
        on,
        most: MILLIONTH * s.get("most"),
        full: TESLA * s.get("full"),
        elastic: bodies.iter().map(elastic).collect(),
    }
}

/// How a material answers the field at `kelvin`.
fn law(name: &str, data: &Data, kelvin: f64) -> Result<MagneticLaw, AnalysisError> {
    let refuse = |why: String| AnalysisError::Condition(format!("{name}: {why}"));
    if data.has(Property::Magnetization) {
        let points = data.magnetization_at(kelvin);
        return points
            .map(MagneticLaw::Curve)
            .map_err(|e| refuse(e.to_string()));
    }
    if data.has(Property::Permeability) {
        let value = data.permeability_at(kelvin);
        return value
            .map(MagneticLaw::Straight)
            .map_err(|e| refuse(e.to_string()));
    }
    match data.family {
        Family::Metal => Err(refuse(
            "its material has neither a B-H curve nor a relative permeability".into(),
        )),
        _ => Ok(MagneticLaw::Straight(1.0)),
    }
}

/// The bodies picked as a stack of sheets, `on` them.
pub(in crate::forms) fn stack(
    l: &Item<Kept>,
    on: Vec<BodyFace>,
    bodies: &[BodyOf],
    kelvin: f64,
) -> Result<Option<SheetStack>, AnalysisError> {
    let Kept::Form(f) = &l.what else {
        return Ok(None);
    };
    if f.of.id != MAGNETIC.loads[4].id {
        return Ok(None);
    }
    let s = &f.settings;
    let along = match s.chosen("grain") {
        "x" => Some(DVec3::X),
        "y" => Some(DVec3::Y),
        "z" => Some(DVec3::Z),
        "typed" => Some(DVec3::new(
            s.get("grain_x"),
            s.get("grain_y"),
            s.get("grain_z"),
        )),
        _ => None,
    };
    let across = |b: &BodyOf| {
        let data = b.material.as_ref().map(|m| m.full_data());
        let Some(data) = data.filter(|d| d.has(Property::Magnetization)) else {
            return Ok(None);
        };
        data.magnetization_across_at(kelvin)
            .map_err(|e| AnalysisError::Condition(format!("{}: {e}", b.name)))
    };
    let grain = match along {
        Some(along) => Some(SheetGrain {
            along,
            across: bodies.iter().map(across).collect::<Result<_, _>>()?,
        }),
        None => None,
    };
    Ok(Some(SheetStack {
        name: l.name.clone(),
        on,
        filled: s.get("filled"),
        grain,
    }))
}

/// The flux density from outside that a load gives, V·s/mm².
fn outer(load: &Kept) -> DVec3 {
    match load {
        Kept::Form(f) if f.of.id == MAGNETIC.loads[5].id => {
            let s = &f.settings;
            TESLA * DVec3::new(s.get("x"), s.get("y"), s.get("z"))
        }
        _ => DVec3::ZERO,
    }
}

/// A body as both kinds of magnetic field take it.
pub(in crate::forms) fn body<'a>(
    b: &'a BodyOf,
    mesh: MeshSpec,
    kelvin: f64,
) -> Result<MagneticBody<'a>, AnalysisError> {
    let none = || AnalysisError::Condition(format!("{} has no material", b.name));
    let data = b.material.as_ref().ok_or_else(none)?.full_data();
    let hot = |e: PropertyError| AnalysisError::Condition(format!("{}: {e}", b.name));
    // A value that is there but not at this temperature is not passed over.
    let at = |given: Property, value: Result<f64, PropertyError>| match (data.has(given), value) {
        (false, _) => Ok(None),
        (true, Ok(v)) => Ok(Some(v)),
        (true, Err(e)) => Err(hot(e)),
    };
    Ok(MagneticBody {
        name: b.name.to_owned(),
        solid: &b.solid.solid,
        mesh,
        law: law(b.name, &data, kelvin)?,
        resistivity: at(Property::Resistivity, data.resistivity_at(kelvin))?,
        remanence: at(Property::Remanence, data.remanence_at(kelvin))?,
        coercivity: at(Property::Coercivity, data.coercivity_at(kelvin))?,
    })
}

impl OnBodies for MagneticEngine {
    fn stages(&self, study: &Study) -> usize {
        let own = study.kind.form().filter(|f| f.settings.is_on("before"));
        2 + own.map_or(0, |f| Before::solutions(f.settings.get("before_times")))
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == MAGNETIC.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the field"))?;
        let kelvin = job.kelvin();
        let on =
            |l: &Item<Kept>| on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        let source = |l: &Item<Kept>| {
            Some(MagneticSource {
                name: l.name.clone(),
                gives: gives(&l.what)?,
                on: on(l),
            })
        };
        let at = |kelvin: f64| {
            (bodies.iter().zip(meshes(job, bodies)))
                .map(|(b, mesh)| body(b, mesh, kelvin))
                .collect::<Result<Vec<_>, AnalysisError>>()
        };
        let s = &own.settings;
        let mut extra = MagneticExtra {
            outer: job.study.loads.iter().map(|l| outer(&l.what)).sum(),
            bend: s.get("knee"),
            ..MagneticExtra::default()
        };
        let mut sources = Vec::new();
        for l in &job.study.loads {
            if let Kept::Form(f) = &l.what {
                if f.of.id == MAGNETIC.loads[6].id {
                    let own = circuit(&l.name, on(l), &f.settings);
                    extra.circuits.push(own);
                }
                if f.of.id == MAGNETIC.loads[0].id && f.settings.is_on("turned") {
                    extra.turned.push(sources.len());
                }
            }
            if let Kept::Form(f) = &l.what {
                if f.of.id == MAGNETIC.loads[7].id {
                    extra
                        .stretches
                        .push(stretches(&l.name, on(l), &f.settings, bodies));
                }
                if f.of.id == MAGNETIC.loads[8].id {
                    extra.held.extend(on(l));
                }
            }
            sources.extend(source(l));
            extra.stacks.extend(stack(l, on(l), bodies, kelvin)?);
        }
        if s.is_on("before") {
            extra.before = Some(Before {
                bodies: at(s.get("before_at"))?,
                times: s.get("before_times"),
            });
        }
        let case = MagneticCase {
            sources,
            bodies: at(kelvin)?,
            room: space_room(&own.settings),
            around: own.settings.get("permeability"),
            second_order: job.parabolic(),
            extra,
        };
        let mut found = match asked(job) {
            Some(refine) => compute_magnetic_finer(&case, refine, watch)?,
            None => compute_magnetic(&case, watch)?,
        };
        found.notes.extend(told(job, found.finer.take()));
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(outcome::computed(found, &ids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_matdata::ROOM_TEMPERATURE;

    #[test]
    fn loads_reach_the_engine_in_its_units() {
        let magnet = Filled::usual(MAGNETIC.loads[3]);
        let of_material = MagneticGives::Magnet {
            way: Magnetized::OutOfFace,
            remanence: None,
        };
        assert_eq!(gives(&Kept::Form(magnet)), Some(of_material));
        let own = magnet.with("remanence", 1.2).unwrap();
        let own = own.with("way", 6.0).unwrap();
        let Some(MagneticGives::Magnet { way, remanence }) = gives(&Kept::Form(own)) else {
            panic!("no magnet");
        };
        assert_eq!(way, Magnetized::Along(DVec3::NEG_Z));
        assert!((remanence.unwrap() - 1.2e-6).abs() < 1e-18);

        let coil = Filled::usual(MAGNETIC.loads[0])
            .with("turns", 40.0)
            .unwrap();
        let Some(MagneticGives::Coil { turns, way, .. }) = gives(&Kept::Form(coil)) else {
            panic!("no coil");
        };
        assert_eq!((turns, way), (40.0, Way::Wound));
        assert_eq!(gives(&Kept::Pressure(1.0)), None);

        let earth = Filled::usual(MAGNETIC.loads[5]).with("z", 5e-5).unwrap();
        let earth = Kept::Form(earth);
        assert_eq!(gives(&earth), None);
        assert!((outer(&earth) - DVec3::Z * 5e-11).length() < 1e-24);
        assert_eq!(MAGNETIC.loads[4].id, "sheet_stack");
        assert_eq!(MAGNETIC.loads[6].id, "steady_circuit");
        let back = coil.with("turned", 1.0).unwrap();
        let back = gives(&Kept::Form(back));
        assert!(matches!(back, Some(MagneticGives::Coil { current, .. }) if current == -1.0));
    }

    #[test]
    fn iron_has_to_say_how_it_answers() {
        let find = |name: &str| kangal_matdata::builtin::find(name).unwrap();
        let of = |name: &str| law(name, &find(name), ROOM_TEMPERATURE);
        assert!(matches!(of("Steel S235"), Ok(MagneticLaw::Curve(_))));
        assert_eq!(of("PTFE").unwrap(), MagneticLaw::Straight(1.0));
        assert_eq!(of("Magnet NdFeB N42").unwrap(), MagneticLaw::Straight(1.03));
        assert!(of("Steel C45").is_err());
    }
}
